"""Read-only lookup evidence contract. Never opens a runtime or compiles code."""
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
 if any(not isinstance(s,str) or len(s)>2000 for s in [kind,key,after,limit]):raise ValueError('Character arguments required')
 kind,key,after,limit=(s.rstrip(' ') for s in [kind,key,after,limit])
 if kind not in FILES or not (ident(key) if kind=='O' else name(key)) or (after and not ident(after)) or not integer(limit,20):raise ValueError('Invalid lookup arguments')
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
