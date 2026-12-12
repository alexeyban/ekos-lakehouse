"""EKOS RFC 0298: pages for people — pattern first, codes with labels, tables without blanks,
unfilled manual sections out of sight."""

from lakehouse_docs import md
from lakehouse_docs.governance import _expression
from lakehouse_docs.project import Model, ModelColumn, apply_labels
from lakehouse_docs.project import Test as DbtTest
from lakehouse_docs.steps import Step, collapse_steps


def flag(c: str) -> Step:
    return Step(f"(result) `{c}` = computed as `CASE \"{c}\" WHEN 'Y' THEN TRUE WHEN 'N' THEN FALSE END`.")


def test_nineteen_flags_are_one_line_and_the_other_steps_stay():
    # TR-453 (iDempiere C_ORDER): 24 steps, 19 of them the same Y/N → boolean.
    flags = [f"F{i}" for i in range(19)]
    steps = [Step("(bronze) Read `bronze_idem_ADEMPIERE.C_ORDER`."), Step("(bronze) Keep every input column."),
             Step("(result) Read `bronze`."), *[flag(c) for c in flags],
             Step("(result) Rename `_ekos_loaded_at` to `_ekos_bronze_loaded_at`."),
             Step("(result) Pass through `C_ORDER_ID` and 61 more.")]
    lines = collapse_steps(steps)
    assert len(lines) == 6, lines
    assert lines[3].startswith("19 Y/N flags become booleans (`Y` true, `N` false): `F0`, `F1`"), lines[3]
    assert lines[4] == "(result) Rename `_ekos_loaded_at` to `_ekos_bronze_loaded_at`."
    # Five of a kind stay as they are.
    assert collapse_steps([flag(c) for c in "ABCDE"]) == [s.text for s in (flag(c) for c in "ABCDE")]


def test_codes_carry_their_labels_from_the_test_or_the_ledger():
    t = DbtTest("accepted_values", "DOCSTATUS", "code-list", None, {"values": ["CO", "DR", "??"]},
             labels={"CO": "Completed", "DR": "Drafted"})
    assert t.values_text() == "`CO` Completed, `DR` Drafted, `??` (label unknown)"
    assert t.shown().startswith("accepted values `CO` Completed")
    assert t.describe() == "accepted_values ['CO', 'DR', '??']", "the id key does not change"
    assert _expression(t) == "`DOCSTATUS` is one of `CO` Completed, `DR` Drafted, `??` (label unknown)"
    bare = DbtTest("accepted_values", "DOCSTATUS", "code-list", None, {"values": ["CO", "DR"]})
    m = Model("ADEMPIERE__C_ORDER", "silver", "x.sql", "", columns=[ModelColumn("DOCSTATUS", tests=[bare])])
    apply_labels({m.name: m}, {"c_order": {"docstatus": {"CO": "Completed", "DR": "Drafted"}}})
    assert bare.values_text() == "`CO` Completed, `DR` Drafted"
    none = DbtTest("accepted_values", "RATING", None, None, {"values": ["G", "PG"]})
    assert none.values_text() == "`G`, `PG` (label unknown)"


def test_blank_and_uniform_columns_leave_the_table():
    rows = [(f"c{i}", "", "not run", "x" if i == 0 else "") for i in range(10)]
    out = md.table(["Column", "Empty", "Status", "Note"], rows)
    assert out.startswith("Status: not run (all 10 rows).\n\n| Column |\n")
    assert "Note is given for 1 of 10 rows only: c0 (x)." in out
    assert "Empty" not in out


def test_an_unfilled_manual_section_waits_at_the_end_and_a_filled_one_stays():
    page = ("# T\n\nA lead sentence for the reader of this page.\n\n## Why\n\n" + md.manual("w", "_Why it exists._")
            + "\n## Owner\n\n" + md.manual("o", "The sales desk."))
    s = md.settle_manual(page)
    assert "## Why" not in s and "_Why it exists._" not in s
    assert "## Owner\n\n<!-- ekos:manual id=\"o\" -->\nThe sales desk." in s
    assert s.endswith(md.TO_FILL + '\n<!-- ekos:manual id="w" -->\n<!-- Why it exists. -->\n<!-- /ekos:manual -->\n'), s
    assert md.settle_manual(s) == s
