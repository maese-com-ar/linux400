#!/usr/bin/env python3
"""Pure formatting and input tests for the ORDAPP captured-page view."""
import io
import json
import unittest
from order_entry_search_support import MAX_VIEW_INPUT, main, render_page


def row(kind="C", identifier="C1", key="Same", **values):
    result = {"type": kind, "id": identifier, "rev": "1"}
    if kind in ["C", "A"]:
        result.update(name=key, active="Y")
    if kind == "A":
        result["price"] = "999999.99"
    if kind == "O":
        result.update(cid=key, net="9999999999999999.99", lines="8", state="OPEN")
    return dict(result, **values)


def page(rows, kind="C", key="Same", more=False):
    footer = {"type": kind, "key": key, "count": len(rows), "more": more,
              "after": rows[-1]["id"] if more and rows else ""}
    return "\n".join(["ORDSEARCH_ROW " + json.dumps(r) for r in rows]
                     + ["ORDSEARCH_PAGE " + json.dumps(footer)])


class NoInput:
    def read(self, count):
        raise AssertionError("Input must not be read")


class SearchPresentation(unittest.TestCase):
    def cli(self, text, *arguments):
        out, error = io.StringIO(), io.StringIO()
        result = main(["--type", "C", "--key", "Same", *arguments],
                      input_stream=io.StringIO(text), output_stream=out, error_stream=error)
        return result, out.getvalue(), error.getvalue()

    def test_client_columns_preserve_distinct_ids_for_duplicate_names(self):
        view = render_page(page([row(), row(identifier="C2")]), "C", "Same")
        self.assertIn("Clientes", view)
        self.assertIn("ID  NOMBRE", view)
        self.assertIn("C1  Same", view)
        self.assertIn("C2  Same", view)
        self.assertIn("Filas: 2 | Limite: 10", view)

    def test_article_price_is_displayed_as_its_exact_string(self):
        view = render_page(page([row("A", "A1", active="N")], "A"), "A", "Same")
        self.assertIn("PRECIO", view)
        self.assertIn("999999.99", view)
        self.assertIn("N", view)

    def test_large_order_amount_and_revision_are_not_rounded(self):
        view = render_page(page([row("O", "O1", "C1", rev="2147483647")],
                                "O", "C1"), "O", "C1")
        self.assertIn("9999999999999999.99", view)
        self.assertIn("2147483647", view)
        self.assertIn("CLIENTE", view)
        self.assertIn("OPEN", view)

    def test_long_group_name_is_visible_in_full_above_abbreviated_cells(self):
        key = "A" * 64
        view = render_page(page([row(key=key)], key=key), "C", key)
        self.assertIn(json.dumps(key), view.splitlines()[0])
        self.assertIn("A" * 29 + "...", view)
        self.assertIn("NOMBRE abreviado", view)

    def test_empty_page_has_clear_end_without_continuation(self):
        view = render_page(page([]), "C", "Same")
        self.assertIn("Sin resultados", view)
        self.assertIn("Fin de los resultados", view)
        self.assertNotIn("CALL", view)

    def test_next_query_uses_last_emitted_id_and_same_group_and_limit(self):
        view = render_page(page([row(), row(identifier="C2")], more=True),
                           "C", "Same", limit="2")
        self.assertIn("Continuar despues del ID: C2", view)
        self.assertIn("PARM('C' 'Same' 'C2' '2')", view)

    def test_full_last_page_does_not_invent_a_next_query(self):
        view = render_page(page([row()]), "C", "Same", limit="1")
        self.assertNotIn("Siguiente consulta", view)
        self.assertIn("Fin de los resultados", view)

    def test_maximum_page_displays_twenty_rows_and_last_id_continuation(self):
        rows = [row(identifier="C" + str(n)) for n in range(20)]
        view = render_page(page(rows, more=True), "C", "Same", limit="20")
        self.assertIn("Filas: 20 | Limite: 20", view)
        self.assertIn("PARM('C' 'Same' 'C19' '20')", view)

    def test_view_preserves_received_row_order(self):
        identifiers = ["C2", "C10", "C1"]
        view = render_page(page([row(identifier=n) for n in identifiers]), "C", "Same")
        shown = [line.split()[0] for line in view.splitlines()
                 if line.split() and line.split()[0] in identifiers]
        self.assertEqual(shown, identifiers)

    def test_requested_after_id_is_visible_without_a_page_number_claim(self):
        view = render_page(page([row(identifier="C2")]), "C", "Same", after="C1")
        self.assertIn("Despues del ID: C1", view)
        self.assertNotIn("Pagina 2", view)

    def test_continuation_quotes_apostrophes_and_preserves_backslash(self):
        key = "O'Brien \\ Example"
        view = render_page(page([row(key=key)], key=key, more=True),
                           "C", key, limit="1")
        self.assertIn("PARM('C' 'O''Brien \\ Example' 'C1' '1')", view)

    def test_order_continuation_uses_customer_key(self):
        view = render_page(page([row("O", "O1", "C1")], "O", "C1", True),
                           "O", "C1", limit="1")
        self.assertIn("PARM('O' 'C1' 'O1' '1')", view)

    def test_internal_spaces_in_group_name_are_preserved(self):
        key = "Two  spaces"
        view = render_page(page([row(key=key)], key=key), "C", key)
        self.assertIn('"Two  spaces"', view)

    def test_invalid_query_parameters_do_not_read_input(self):
        for limit in ["0", "21", "01", "+1", "-1", ""]:
            with self.subTest(limit=limit):
                out, error = io.StringIO(), io.StringIO()
                code = main(["--type", "C", "--key", "Same", "--limit", limit],
                            input_stream=NoInput(), output_stream=out, error_stream=error)
                self.assertEqual(code, 2)
                self.assertEqual(out.getvalue(), "")
                self.assertIn("Entrada invalida", error.getvalue())

    def test_malformed_page_never_prints_a_partial_table(self):
        for text in ["ORDSEARCH_ROW " + json.dumps(row()),
                     page([row(), row()]),
                     page([row(key="Other")]),
                     "ORDSEARCH_PAGE {not-json}"]:
            with self.subTest(text=text):
                code, out, error = self.cli(text)
                self.assertEqual(code, 2)
                self.assertEqual(out, "")
                self.assertIn("Entrada invalida", error)

    def test_oversized_captured_text_is_rejected(self):
        code, out, error = self.cli("x" * (MAX_VIEW_INPUT + 1))
        self.assertEqual(code, 2)
        self.assertEqual(out, "")
        self.assertIn("65536", error)

    def test_cli_success_prints_only_the_complete_view(self):
        code, out, error = self.cli(page([row()]))
        self.assertEqual(code, 0)
        self.assertIn("Clientes", out)
        self.assertNotIn("ORDSEARCH_ROW", out)
        self.assertEqual(error, "")

    def test_help_describes_types_and_id_continuation_without_reading_input(self):
        out, error = io.StringIO(), io.StringIO()
        code = main(["--help"], input_stream=NoInput(),
                    output_stream=out, error_stream=error)
        self.assertEqual(code, 0)
        self.assertIn("--after", out.getvalue())
        self.assertIn("articulos", out.getvalue())
        self.assertEqual(error.getvalue(), "")

    def test_missing_or_unknown_type_is_a_normal_cli_input_error(self):
        for arguments in [[], ["--type", "X", "--key", "Same"]]:
            with self.subTest(arguments=arguments):
                out, error = io.StringIO(), io.StringIO()
                code = main(arguments, input_stream=NoInput(),
                            output_stream=out, error_stream=error)
                self.assertEqual(code, 2)
                self.assertEqual(out.getvalue(), "")
                self.assertIn("error", error.getvalue())

    def test_nontext_input_is_rejected_by_the_view(self):
        with self.assertRaises(ValueError):
            render_page(b"bytes", "C", "Same")

    def test_captured_response_json_displays_its_message(self):
        text = page([row()])
        captured = json.dumps({"version": 1, "code": "CPF0000", "message": text})
        self.assertEqual(render_page(captured, "C", "Same"), render_page(text, "C", "Same"))

    def test_unsuccessful_response_is_not_displayed_as_a_page(self):
        captured = json.dumps({"version": 1, "code": "CPF0006", "message": page([row()])})
        code, out, error = self.cli(captured)
        self.assertEqual((code, out), (2, ""))
        self.assertIn("Entrada invalida", error)

    def test_response_version_and_message_types_are_checked(self):
        for change in [{"version": True}, {"version": 2}, {"message": []}]:
            with self.subTest(change=change):
                value = {"version": 1, "code": "CPF0000", "message": page([row()]), **change}
                with self.assertRaises(ValueError):
                    render_page(json.dumps(value), "C", "Same")

    def test_duplicate_response_properties_are_rejected(self):
        with self.assertRaises(ValueError):
            render_page('{"version":1,"code":"CPF0006","code":"CPF0000","message":""}',
                        "C", "Same")


if __name__ == "__main__":
    unittest.main()
