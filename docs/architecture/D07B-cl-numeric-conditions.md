# R09/F07: exact numeric conditions in compiled CL

Correction,2026-10-18, frome0f4dd8e289414d7364579fde5e0d51195d9c5c3.
The original minimum explicitly requires CL typed variables, conditions and
loops. The existing C backend already classifies numeric conditions, but used
atof for ordering and strcmp for equality. Actual baseline programs took the
wrong branch for9007199254740992.03 versus9007199254740992.02 and1.00 versus1.
This corrects an existing functional path; it does not add arithmetic syntax.

## Comparison and control flow

The six numeric comparisons EQ/NE/GT/LT/GE/LE and their existing aliases now
compare the exact stored operand text. Leading sign, zero padding, fractional
zeros and signed zero have their numerical meaning:1.00 equals1, -0 equals0.
Ordering keeps every digit, including fractions beyond the exact integer range
of a double. No rounded or floating value determines the comparison.

The compiler's existing operand classification is retained: declarations
recognized as DEC/INT and numeric literals participate when both operands are
numeric. Numeric-looking quoted literals retain that existing recognition;
CHAR variables and mixed character comparisons keep the old lexical path.
This is not a general coercion/type-system redesign. Literal recognition alone
does not use a parsed floating value for the comparison.

A private generated-C helper reads digit views, compares signs and decimal
positions, then significant digits with virtual zero padding. It does not
allocate expanded exponents or call a numeric runtime ABI. Existing finite
scientific notation is retained, bounded to absolute exponent1000000 and at
most1000000 mantissa digits. ASCII outer whitespace is allowed for stored
numeric fields; internal junk, empty operands, NaN/Infinity, malformed numbers
and exceeded bounds produce CPF0006. No saturation, silent conversion to zero
or underflow/overflow to a floating value.

IF validates evaluation before choosing either branch. DOWHILE/DOUNTIL validate
each evaluation before executing the body, retaining the backend's existing
pre-test control-flow model. Invalid evaluation skips both IF branches or
leaves the loop. Adjacent command monitors, program monitors and uncaught CPF
propagation use the established D05X machinery, exactly once, without retrying
the condition. A monitor may perform its explicitly requested effect; an
uncaught error does not execute the body or later commands.

## Scope and compatibility

The helper is private to newly emitted C programs; headers, runtime protocol,
command metadata and native C/COBOL result ABI are unchanged. Existing compiled
programs must be recompiled to receive the fix. LLVM numeric lowering is
explicitly rejected in source until an exact implementation is qualified;
LLVM tooling was not installed or tested in this increment.

DCL/CHGVAR storage, LEN/precision/scale enforcement, parameter copying,
arithmetic expressions and mixed-type coercion are not changed. Comparison is
exact for the operand text actually stored; this does not repair an operand
that an earlier assignment or parameter copy already truncated. General typed
CL/parameter/reference ABI remains an original open requirement. This does not
certify IBM source compatibility or close F07/G07.

Continuation2026-10-19: [D05AM](D05AM-cl-decimal-receipt.md) constrains one typed
RTVDTAARA receipt to identical explicit precision/scale. It does not extend
LEN enforcement to other assignments or change the general ABI above.

[D07E](D07E-cl-assignment-bounds.md) subsequently rejects copies exceeding the
actual C storage capacity and makes self-assignment safe. It preserves numeric
text before comparison without adding general precision/scale enforcement.

[D07G](D07G-cl-relational-validation.md) rejects unsupported/dynamic relational
operators before code generation with a located CPF0006. All six comparisons
and their18 existing spellings retain the numeric and lexical semantics above.

## Verification

Four new Rust units compile and run generated C: exact fraction/equality/sign/
exponent decisions, both invalid IF branches skipped with one handler, invalid
WHILE/UNTIL and program monitors, and uncaught failure without later output.
Existing character, control flow and escape tests remain regression coverage.
An initial new test used unsupported ELSE CMD syntax; it was corrected to the
existing THEN(DO)/ELSE/ENDDO grammar without extending the parser.

`scripts/test/test_cl_numeric_conditions.py` compares600 actual compiled CL
conditions with an independent Python Decimal oracle, including63+digits,
padding, signed zero and finite exponents outside double range. It also checks
loops and malformed/nonfinite values. The authenticated circuit compiles a
cataloged program, reads an exact decimal area, chooses the right branch and
changes a flag in the caller's job. An uncaught CPF0006 returns through CALL
without branch/later writes; its local monitor performs only its own write.

Final counts and all attempts are recorded in saved-environment evidence
`evidence/cl-numeric-conditions-20261018/VALIDATION.json`; BASELINE-FAILURES.json
preserves the two failing old programs. Broader original gaps and their actual
blockers are in [the backlog review](../plan/backlog-review-20261018.md).
