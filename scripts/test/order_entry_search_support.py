"""ORDAPP page protocol and terminal presentation of captured search results."""
import json
import re

FILES={'C':('CUSTNAME','CUSTOMER','NAME','CID'), 'A':('ARTNAME','ARTICLES','NAME','SKU'), 'O':('ORDCUST','ORDHDR','CID','OID')}
FIELDS={'C':('id','name','active','rev'),'A':('id','name','price','active','rev'),'O':('id','cid','rev','net','lines','state')}
CONTRACT='order-search-lf-v1'

def ident(s):return isinstance(s,str) and re.fullmatch('[A-Z0-9_]{1,10}',s) is not None

def name(s):return isinstance(s,str) and 1<=len(s)<=64 and s[-1]!=' ' and all(32<=ord(c)<=126 for c in s)

def integer(s,maximum):return isinstance(s,str) and re.fullmatch('[1-9][0-9]{0,18}',s) is not None and int(s)<=maximum

def money(s,digits):return isinstance(s,str) and re.fullmatch(r'(?:0|[1-9][0-9]{0,'+str(digits-1)+r'})\.[0-9]{2}',s) is not None

def request(kind,key,after='',limit='10'):
 for option,value in [('--type',kind),('--key',key),('--after',after),('--limit',limit)]:
  if not isinstance(value,str):raise ValueError(option+' requires text')
  if len(value)>2000:raise ValueError(option+' exceeds the 2000-character input limit')
 kind,key,after,limit=(s.rstrip(' ') for s in [kind,key,after,limit])
 if kind not in FILES:raise ValueError('--type must be C, A or O')
 if kind=='O' and not ident(key):raise ValueError('--key for O must be a customer ID of 1-10 characters from A-Z, 0-9 or _')
 if kind!='O' and not name(key):raise ValueError('--key for C/A must be an exact, nonempty name of 1-64 printable ASCII characters')
 if after and not ident(after):raise ValueError('--after must be an exclusive ID of 1-10 characters from A-Z, 0-9 or _. Omit it for the first page')
 if not integer(limit,20):raise ValueError('--limit must be an integer in the range 1-20 without a sign or leading zeros')
 def literal(value):return "'"+value.replace("'","''")+"'"
 def keys(values):return literal(json.dumps(values,ensure_ascii=True,separators=(',',':')))
 commands=[f'L400RCD OP(OPEN) ID(OASEARCH) FILE(ORDAPP/{FILES[kind][0]}) MODE(*INPUT)',
           f"L400RCD OP({'SETGT' if after else 'SETLL'}) ID(OASEARCH) KEYS({keys([key,after] if after else [key])})",
           f'L400RCD OP(READE) ID(OASEARCH) KEYS({keys([key])})',
           'L400RCD OP(CLOSE) ID(OASEARCH)']
 return {'type':kind,'key':key,'after':after,'limit':int(limit),'commands':commands}

def validate_row(row,kind,key):
 if not isinstance(row,dict) or set(row)!={'type',*FIELDS[kind]} or row['type']!=kind or not ident(row['id']):raise ValueError('Wrong row schema or identity')
 if not integer(row['rev'],2147483647):raise ValueError('Invalid revision')
 if kind in ('C','A'):
  if row['name']!=key or not name(row['name']) or row['active'] not in ['Y','N']:raise ValueError('Wrong name group or activation')
  if kind=='A' and not money(row['price'],6):raise ValueError('Invalid price')
 elif row['cid']!=key or not ident(row['cid']) or not money(row['net'],16) or not integer(row['lines'],8) or row['state'] not in ['OPEN','CANCELED','CLOSED']:raise ValueError('Invalid order row/group')
 return row

def unique_object(pairs):
 out={}
 for key,value in pairs:
  if key in out:raise ValueError('Duplicate JSON key')
  out[key]=value
 return out

def parse_output(text,query):
 rows=[];footer=None
 for line in text.splitlines():
  if line.startswith('ORDSEARCH_ROW '):
   if footer is not None:raise ValueError('Row after footer')
   row=validate_row(json.loads(line[len('ORDSEARCH_ROW '):],object_pairs_hook=unique_object),query['type'],query['key'])
   if row['id']==query['after'] or row['id'] in {r['id'] for r in rows}:raise ValueError('Repeated/excluded identity')
   rows.append(row)
  elif line.startswith('ORDSEARCH_PAGE '):
   if footer is not None:raise ValueError('Duplicate footer')
   footer=json.loads(line[len('ORDSEARCH_PAGE '):],object_pairs_hook=unique_object)
 if not isinstance(footer,dict) or set(footer)!={'type','key','count','more','after'}:raise ValueError('Missing/malformed complete page')
 if footer['type']!=query['type'] or footer['key']!=query['key'] or type(footer['count']) is not int or footer['count']!=len(rows) or len(rows)>query['limit'] or type(footer['more']) is not bool:raise ValueError('Wrong page domain/count')
 expected=rows[-1]['id'] if footer['more'] and len(rows)==query['limit'] else ''
 if footer['more'] and (not rows or len(rows)!=query['limit']):raise ValueError('Invalid lookahead claim')
 if footer['after']!=expected:raise ValueError('Invalid continuation')
 return {'rows':rows,'page':footer}


# Presentation of a complete, already captured page. These functions are pure.
TITLES = {"C": "Customers", "A": "Articles", "O": "Orders"}
COLUMNS = {
    "C": [("id", "ID"), ("name", "NAME"), ("active", "ACTIVE"), ("rev", "REV")],
    "A": [("id", "ID"), ("name", "NAME"), ("price", "PRICE"),
          ("active", "ACTIVE"), ("rev", "REV")],
    "O": [("id", "ID"), ("cid", "CUSTOMER"), ("net", "NET"),
          ("lines", "LINES"), ("state", "STATUS"), ("rev", "REV")],
}
MAX_VIEW_INPUT = 65536
NAME_WIDTH = 32


def next_command(query, page):
    """Return the next CALL text, or None at the end of the group."""
    if not page["more"]:
        return None

    def literal(value):
        return "'" + value.replace("'", "''") + "'"

    values = [query["type"], query["key"], page["after"], str(query["limit"])]
    return "CALL PGM(ORDAPP/FINDRUN) PARM(" + " ".join(map(literal, values)) + ")"


def render_page(text, kind, key, after="", limit="10"):
    """Validate the entire captured page before producing its terminal view."""
    if not isinstance(text, str) or len(text) > MAX_VIEW_INPUT:
        raise ValueError("Captured output must not exceed 65536 characters")
    if text.lstrip().startswith("{"):
        captured = json.loads(text, object_pairs_hook=unique_object)
        if (not isinstance(captured, dict) or type(captured.get("version")) is not int
                or captured["version"] != 1 or captured.get("code") != "CPF0000"
                or not isinstance(captured.get("message"), str)):
            raise ValueError("The JSON capture must be a successful version 1 response with a message")
        text = captured["message"]
    query = request(kind, key, after, limit)
    result = parse_output(text, query)
    kind = query["type"]
    group = "customer" if kind == "O" else "exact name"
    lines = [TITLES[kind] + " | " + group + ": " + json.dumps(query["key"], ensure_ascii=True)]
    if query["after"]:
        lines.append("After ID: " + query["after"])
    lines.append("Rows: " + str(len(result["rows"])) + " | Limit: " + str(query["limit"]))
    if not result["rows"]:
        lines.append("No results for this query.")
    else:
        columns = COLUMNS[kind]
        cells = []
        shortened = False
        for row in result["rows"]:
            values = []
            for field, _ in columns:
                value = row[field]
                if field == "name" and len(value) > NAME_WIDTH:
                    value = value[:NAME_WIDTH - 3] + "..."
                    shortened = True
                values.append(value)
            cells.append(values)
        widths = [max(len(title), *(len(row[i]) for row in cells))
                  for i, (_, title) in enumerate(columns)]
        numeric = {"price", "net", "lines", "rev"}

        def aligned(values):
            return "  ".join(value.rjust(width) if field in numeric else value.ljust(width)
                             for (field, _), value, width in zip(columns, values, widths)).rstrip()

        lines.extend([aligned([title for _, title in columns]),
                      "  ".join("-" * width for width in widths)])
        lines.extend(aligned(row) for row in cells)
        if shortened:
            lines.append("NAME shortened. The complete value appears in the group key.")
    continuation = next_command(query, result["page"])
    if continuation:
        lines.extend(["More results available. Continue after ID: " + result["page"]["after"],
                      "Next query:", continuation])
    else:
        lines.append("End of results for this group.")
    return "\n".join(lines) + "\n"


def main(argv=None, *, input_stream=None, output_stream=None, error_stream=None):
    """Format stdin only; the suggested continuation is displayed as text."""
    import argparse
    import contextlib
    import sys

    input_stream = sys.stdin if input_stream is None else input_stream
    output_stream = sys.stdout if output_stream is None else output_stream
    error_stream = sys.stderr if error_stream is None else error_stream
    parser = argparse.ArgumentParser(
        prog="ordapp-search-view",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        description="Display a saved ORDSEARCH page from plain text or a JSON response "
                    "and show how to continue by ID.",
        epilog="First page:\n"
               "  python3 scripts/test/order_entry_search_support.py "
               "--type C --key Same --limit 20 < output.txt\n"
               "Next page with a new capture:\n"
               "  python3 scripts/test/order_entry_search_support.py "
               "--type C --key Same --after C20 --limit 20 < next.txt\n\n"
               "Type, key, AFTER and limit must match the captured query.\n"
               "C/A require exact case-sensitive names and do not match prefixes.\n"
               "Trailing space padding in CL arguments is ignored.\n"
               "For a name starting with a hyphen, use --key=-Name.\n"
               "Continuation excludes the last ID, with no page count or snapshot between pages.")
    parser.add_argument("--type", choices=["C", "A", "O"], required=True, dest="kind",
                        help="C: customers, A: articles, O: orders for a customer")
    parser.add_argument("--key", required=True,
                        help="C/A: printable ASCII name of 1-64 characters. "
                             "O: customer ID of 1-10 characters from A-Z, 0-9 or _")
    parser.add_argument("--after", default="",
                        help="Exclusive ID of 1-10 characters from A-Z, 0-9 or _. "
                             "Defaults to empty (first page). The ID no longer needs to exist")
    parser.add_argument("--limit", default="10",
                        help="Query limit, an integer in the range 1-20 without a sign or leading zeros "
                             "(default: 10)")
    with contextlib.redirect_stdout(output_stream), contextlib.redirect_stderr(error_stream):
        try:
            args = parser.parse_args(argv)
        except SystemExit as status:
            return int(status.code)
    try:
        # Reject bad parameters before reading a potentially interactive stream.
        request(args.kind, args.key, args.after, args.limit)
        text = input_stream.read(MAX_VIEW_INPUT + 1)
        view = render_page(text, args.kind, args.key, args.after, args.limit)
    except json.JSONDecodeError:
        error_stream.write("Invalid input: the capture contains incomplete or invalid JSON. "
                           "Use the complete page. See --help.\n")
        return 2
    except ValueError as error:
        error_stream.write("Invalid input: " + str(error) + "\n")
        error_stream.write("See --help and use the parameters of the captured query.\n")
        return 2
    output_stream.write(view)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
