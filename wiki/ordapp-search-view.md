# ORDAPP search results

**Waimanu Linux® distribution**

Run the formatter from the source tree to inspect one saved page. It reads
the message text or a successful version 1 JSON response with code `CPF0000`
and a string `message`. It never runs the suggested continuation command.

```sh
python3 scripts/test/order_entry_search_support.py \
  --type C --key Same --limit 1 < page.txt
```

For this query, `page.txt` can contain the following complete page.

```text
ORDSEARCH_ROW {"type":"C","id":"C1","name":"Same","active":"Y","rev":"1"}
ORDSEARCH_PAGE {"type":"C","key":"Same","count":1,"more":true,"after":"C1"}
```

The table shows the group, row count and limit. When more rows exist,
run the displayed command in the console and save the **new** response.

```text
CALL PGM(ORDAPP/FINDRUN) PARM('C' 'Same' 'C1' '1')
```

```sh
python3 scripts/test/order_entry_search_support.py \
  --type C --key Same --after C1 --limit 1 < next.txt
```

## Query parameters

Match the options to the query that produced the capture.

| `--type` | `--key` | Fields |
| --- | --- | --- |
| `C` | Exact customer name | ID, name, active flag, revision |
| `A` | Exact item name | ID, name, price, active flag, revision |
| `O` | Customer ID | Order ID, customer ID, net amount, line count, state, revision |

- Names use 1–64 printable ASCII characters. Case and internal spaces matter.
  Trailing CL space padding is removed. Use `--key=-Name` for a leading dash.
- IDs contain 1–10 uppercase letters, digits or underscores. Omit `--after`
  on the first page or pass an empty string. Subsequent pages start after
  the previous page's last ID, even if that row has since been deleted.
- `--limit` accepts 1–20 without signs or leading zeros and defaults to 10.

Pages are independent reads. Changes between requests can affect results.
There is no total page count. An empty continuation ends the group and
shows the ID used to reach it. Names longer than 32 characters are shortened
only in table rows. The full key, IDs, amounts, states and revisions are
preserved. CL literals double embedded apostrophes.

The formatter validates arguments before reading at most 65,536 characters
of captured data. It checks the entire JSON, group, rows, types, count and
continuation before displaying results. Invalid input returns exit 2
without a partial table. Use `--help` for the local command reference.

## Verify the formatter

```sh
PYTHONPATH=scripts/test python3 -B -m unittest \
  test_order_search_protocol test_order_search_presentation
```

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
