from decimal import Decimal, InvalidOperation, DivisionByZero, ROUND_DOWN, ROUND_HALF_UP, ROUND_UP

Decimal("20"), Decimal(" 3.40 "), Decimal("1_000"), Decimal("-0.00"), Decimal("1E+3"), Decimal("1e-9"), Decimal("NaN"), Decimal("-Infinity")

Decimal(), Decimal(5), Decimal(-7), Decimal(2.5), Decimal(0.1), Decimal(True), Decimal(Decimal("1.10"))

Decimal("abc")

Decimal("")

Decimal(None)

[str(Decimal(text)) for text in ("0", "0.00", "12.3400", "123456789012345678901234567890.12", "0.0000001", "0.000001", "1E5")]

a, b = Decimal("12.345"), Decimal("7")
a + b, a - b, a * b, a / b, a // b, a % b, 1 + a, 1 - a, 2 * a, 100 / a, -a, abs(-a)

Decimal("1") / Decimal("3"), Decimal("2") / 3, Decimal("10") / 4

Decimal(1) / 0

Decimal(0) / 0

Decimal(1) + 1.5

"a" + Decimal(1)

Decimal(1) + "a"

Decimal("12.345").quantize(Decimal("0.01")), Decimal("12.355").quantize(Decimal("0.01")), Decimal("12.345").quantize(Decimal("0.01"), rounding=ROUND_HALF_UP), Decimal("12.349").quantize(Decimal("0.01"), ROUND_DOWN), Decimal("12.001").quantize(Decimal("1"), ROUND_UP)

Decimal("1e30").quantize(Decimal("0.01"))

Decimal("2.5").to_integral_value(), Decimal("3.5").to_integral_value(), Decimal("1000.00").to_integral_value(), Decimal("1E+3").to_integral_value(), Decimal("2.5").to_integral_value(rounding=ROUND_HALF_UP)

Decimal("1.0") == Decimal("1.00"), Decimal("1.0") == 1, 1 == Decimal(1), Decimal("0.5") == 0.5, Decimal("0.1") == 0.1, Decimal("1") == "1", Decimal("1") != 2

Decimal("0.1") < Decimal("0.2"), Decimal("0.1") < 0.1, Decimal(3) > 2, 2 < Decimal(3), Decimal(3) >= 3, Decimal("2.5") <= Decimal("2.50"), max(Decimal(1), Decimal("0.3")), sorted([Decimal("3.3"), Decimal("0.1"), 2])

Decimal(1) < "a"

[format(Decimal(text), rule) for text in ("1234567.891", "0", "-5", "0.005", "1000") for rule in ("", "f", ",f", ".2f", ",.2f", "+.1f", "10.2f", "<10.2f", "010.2f", "*^12.1f", ".0f", ".3g", "g", "e", ".2e", "%", ".1%")]

[format(Decimal(text), rule) for text in ("1E+3", "1E-8", "0E+3", "0.00", "Infinity", "NaN") for rule in ("", "f", ",f", ".2f", ".2e", "g")]

f"{Decimal('3.40')}", f"${Decimal('1234.5'):,.2f}", "%s" % Decimal("1.50"), "{:.1f}".format(Decimal("2.25"))

format(Decimal(1), "x")

int(Decimal("12.9")), int(Decimal("-12.9")), float(Decimal("0.1")), bool(Decimal("0.0")), bool(Decimal("0.1")), round(Decimal("2.675"), 2), round(Decimal("2.5")), round(Decimal("1234.5"), -2)

int(Decimal("NaN"))

{Decimal("1.0"): "a"}[1], {Decimal("0.1"): "b"}[Decimal("0.10")], len({Decimal("1"), 1, 1.0}), hash(Decimal(5)) == hash(5)

Decimal("NaN").is_nan(), Decimal(1).is_finite(), Decimal("Infinity").is_infinite(), Decimal("0.0").is_zero(), Decimal(-1).is_signed()

Decimal("1200.00").normalize(), Decimal("0.500").normalize(), Decimal("0.00").normalize()

sum([Decimal("0.1")] * 10), sum([Decimal("0.10"), Decimal("0.20")], Decimal(0))

import json
json.dumps({"a": Decimal(1)})

isinstance(Decimal(1), Decimal), isinstance(Decimal(1), (int, float)), issubclass(InvalidOperation, ArithmeticError), issubclass(DivisionByZero, ZeroDivisionError), type(Decimal(1)).__name__

try:
    Decimal("x")
except (InvalidOperation, ValueError) as error:
    kind = type(error).__name__
kind
