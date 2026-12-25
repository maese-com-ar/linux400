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

    def test_invalid_key_or_after_explains_the_option_before_reading_input(self):
        cases = [
            (["--type", "C", "--key", ""], "--key", "1-64"),
            (["--type", "A", "--key", "N" * 65], "--key", "1-64"),
            (["--type", "C", "--key", "Café"], "--key", "ASCII"),
            (["--type", "O", "--key", "customer"], "--key", "1-10"),
            (["--type", "O", "--key", "C" * 11], "--key", "1-10"),
            (["--type", "C", "--key", "Same", "--after", "c1"], "--after", "1-10"),
            (["--type", "C", "--key", "Same", "--after", "C" * 11], "--after", "1-10"),
        ]
        for arguments, option, constraint in cases:
            with self.subTest(arguments=arguments):
                out, error = io.StringIO(), io.StringIO()
                code = main(arguments, input_stream=NoInput(),
                            output_stream=out, error_stream=error)
                self.assertEqual((code, out.getvalue()), (2, ""))
                self.assertIn(option, error.getvalue())
                self.assertIn(constraint, error.getvalue())
                self.assertIn("--help", error.getvalue())

    def test_limit_error_identifies_the_option_and_canonical_range(self):
        code, out, error = self.cli("", "--limit", "01")
        self.assertEqual((code, out), (2, ""))
        self.assertIn("--limit", error)
        self.assertIn("1-20", error)
        self.assertIn("ceros iniciales", error)

    def test_maximum_key_and_identifier_lengths_remain_usable(self):
        for kind, key in [("C", "N" * 64), ("A", "N" * 64), ("O", "C123456789")]:
            with self.subTest(kind=kind):
                view = render_page(page([row(kind, "R123456789", key)], kind, key),
                                   kind, key, after="R000000000", limit="20")
                self.assertIn(key, view)
                self.assertIn("R123456789", view)
                self.assertIn("Despues del ID: R000000000", view)

    def test_two_captured_pages_follow_the_same_group_for_each_search_type(self):
        for kind, key in [("C", "Same"), ("A", "Same"), ("O", "C1")]:
            with self.subTest(kind=kind):
                first = render_page(page([row(kind, "R1", key), row(kind, "R2", key)],
                                         kind, key, more=True), kind, key, limit="2")
                second = render_page(page([row(kind, "R3", key)], kind, key),
                                    kind, key, after="R2", limit="2")
                self.assertIn("PARM('" + kind + "' '" + key + "' 'R2' '2')", first)
                self.assertIn("Despues del ID: R2", second)
                self.assertIn("R3", second)
                self.assertIn("Filas: 1 | Limite: 2", second)
                self.assertIn("Fin de los resultados", second)
                self.assertNotIn("Siguiente consulta", second)

    def test_an_empty_continued_page_is_a_normal_end_of_group(self):
        view = render_page(page([]), "C", "Same", after="C1", limit="1")
        self.assertIn("Despues del ID: C1", view)
        self.assertIn("Sin resultados", view)
        self.assertIn("Fin de los resultados", view)
        self.assertNotIn("CALL", view)

    def test_help_explains_parameter_formats_defaults_and_next_capture(self):
        out = io.StringIO()
        code = main(["--help"], input_stream=NoInput(),
                    output_stream=out, error_stream=io.StringIO())
        self.assertEqual(code, 0)
        help_text = " ".join(out.getvalue().split())
        for detail in ["1-64", "1-10", "1-20", "por defecto: 10", "sin signo ni ceros iniciales",
                       "primera pagina", "su nueva captura", "--after C20", "--key=-Nombre",
                       "no un prefijo", "sin total de paginas ni snapshot"]:
            with self.subTest(detail=detail):
                self.assertIn(detail, help_text)

    def test_a_name_starting_with_a_dash_uses_the_documented_cli_syntax(self):
        out, error = io.StringIO(), io.StringIO()
        code = main(["--type", "C", "--key=-Nombre"],
                    input_stream=io.StringIO(page([row(key="-Nombre")], key="-Nombre")),
                    output_stream=out, error_stream=error)
        self.assertEqual((code, error.getvalue()), (0, ""))
        self.assertIn('nombre exacto: "-Nombre"', out.getvalue())

    def test_cl_padding_is_removed_but_internal_name_spaces_are_kept(self):
        view = render_page(page([row(key="Two  spaces")], key="Two  spaces"),
                           "C ", "Two  spaces   ", "   ", "10 ")
        self.assertIn('nombre exacto: "Two  spaces"', view)
        self.assertNotIn("Despues del ID", view)

    def test_malformed_json_has_a_complete_capture_hint_without_partial_output(self):
        for text in ['{"version":', 'ORDSEARCH_PAGE {"type":']:
            with self.subTest(text=text):
                code, out, error = self.cli(text)
                self.assertEqual((code, out), (2, ""))
                self.assertIn("JSON incompleto o invalido", error)
                self.assertIn("pagina completa", error)
                self.assertIn("--help", error)


if __name__ == "__main__":
    unittest.main()
