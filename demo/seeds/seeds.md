<!-- markdownlint-disable MD013 -->

# Seeded bugs for bureau42-demo

Apply with `git apply seed-N.patch` on `s6-python-demo` head (or main once merged). Each leaves all 18 existing tests green.

## Seed 1: rounding of exact halves

**Issue text:** Cents rounding is inconsistent. A line of 1 x 0.025 should round to 0.03 (we round halves up everywhere), but the invoice shows 0.02. 0.035 correctly becomes 0.04, so it looks like it depends on the digit before the 5. Same for VAT: 0.25 net at a rate of 0.10 should give 0.03 VAT but shows 0.02. (example: `round_money(Decimal("0.025"))` returns 0.02, expected 0.03).

**Wrong line:** `src/invoice/model.py`, import and `round_money`: `ROUND_HALF_UP` replaced by `ROUND_HALF_EVEN` (two occurrences). Existing tests only use halves after an odd digit (2.675, 0.015), where both modes agree.

## Seed 2: fixed discount over three or more VAT rates loses a cent

**Issue text:** I have an invoice with three items of 10.00 each, at 7%, 10% and 19% VAT, and a fixed discount of 1.00. The discount line says -1.00, but the net amounts add up to 29.01 instead of 29.00 and the total is 32.50 instead of 32.49. Somewhere a cent of the discount disappears whenever the discount does not divide evenly over the rates.

**Wrong line:** `src/invoice/model.py`, `Invoice.net_by_rate`: the "last rate takes the remainder" branch is removed, so every share is rounded independently (0.33 x 3 = 0.99). Existing tests use one rate for fixed discounts, or a percent discount that splits evenly.

## Seed 3: odd VAT rates are rounded in the printout

**Issue text:** An invoice with one item at a VAT rate of 7.5% (0.075) prints the lines "Net 8%" and "VAT 8%". The amounts are right (VAT 0.75 on 10.00), only the label is wrong; it should say 7.5%. 7% and 19% look fine.

**Wrong line:** `src/invoice/render.py`, `_percent`: `format((rate * 100).normalize(), "f")` replaced by `format(rate * 100, ".0f")`. Existing render tests only use whole-number rates.
