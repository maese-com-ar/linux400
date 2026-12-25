"""Independent rational oracle, preserving exact decimal text without rounding."""
from fractions import Fraction


def canonical(value):
    denominator = value.denominator
    twos = fives = 0
    while denominator % 2 == 0:
        denominator //= 2
        twos += 1
    while denominator % 5 == 0:
        denominator //= 5
        fives += 1
    if denominator != 1:
        return None
    scale = max(twos, fives)
    coefficient = abs(value.numerator) * (10 ** scale) // value.denominator
    text = str(coefficient).zfill(scale + 1)
    if scale:
        text = (text[:-scale] + "." + text[-scale:]).rstrip("0").rstrip(".")
    if value < 0:
        text = "-" + text
    return text if len(text) <= 1023 else None


def evaluate(left, operation=None, right=None):
    try:
        a = Fraction(left)
        if len(left.encode()) > 1023 or canonical(a) is None:
            return None
        if operation is None:
            return canonical(a)
        b = Fraction(right)
        if len(right.encode()) > 1023 or canonical(b) is None:
            return None
        if operation == "+":
            value = a + b
        elif operation == "-":
            value = a - b
        elif operation == "*":
            value = a * b
        elif operation == "/":
            if not b:
                return None
            value = a / b
        else:
            raise ValueError(operation)
        return canonical(value)
    except (ValueError, ZeroDivisionError):
        return None
