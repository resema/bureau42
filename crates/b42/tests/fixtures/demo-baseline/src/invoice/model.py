"""Invoice data model and calculations. Rates are fractions (0.19 = 19 %)."""

from dataclasses import dataclass, field
from decimal import ROUND_HALF_UP, Decimal
from typing import Literal

CENT = Decimal("0.01")


def round_money(value: Decimal) -> Decimal:
    """Round to cents, halves away from zero."""
    return value.quantize(CENT, rounding=ROUND_HALF_UP)


@dataclass(frozen=True)
class LineItem:
    description: str
    quantity: Decimal
    unit_price: Decimal
    vat_rate: Decimal = Decimal("0.19")

    def net(self) -> Decimal:
        """Line total without VAT, in cents."""
        return round_money(self.quantity * self.unit_price)


@dataclass(frozen=True)
class Discount:
    kind: Literal["percent", "fixed"]
    value: Decimal


@dataclass
class Invoice:
    number: str
    items: list[LineItem] = field(default_factory=list)
    discount: Discount | None = None

    def subtotal(self) -> Decimal:
        """Sum of line nets before any discount."""
        return sum((item.net() for item in self.items), Decimal("0.00"))

    def discount_amount(self) -> Decimal:
        """Discount in cents. Raises ValueError if it exceeds the subtotal."""
        if self.discount is None:
            return Decimal("0.00")
        subtotal = self.subtotal()
        if self.discount.kind == "percent":
            amount = round_money(subtotal * self.discount.value / 100)
        else:
            amount = round_money(self.discount.value)
        if amount > subtotal:
            raise ValueError("discount exceeds subtotal")
        return amount

    def net_by_rate(self) -> dict[Decimal, Decimal]:
        """Net amount per VAT rate after discount, sorted by rate.

        The discount is shared between rates in proportion to their net;
        the last rate takes the rounding remainder.
        """
        groups: dict[Decimal, Decimal] = {}
        for item in self.items:
            groups[item.vat_rate] = groups.get(item.vat_rate, Decimal("0.00")) + item.net()
        groups = dict(sorted(groups.items()))
        discount = self.discount_amount()
        subtotal = self.subtotal()
        if discount == 0 or subtotal == 0:
            return groups
        result: dict[Decimal, Decimal] = {}
        remaining = discount
        for i, (rate, net) in enumerate(groups.items()):
            if i == len(groups) - 1:
                share = remaining
            else:
                share = round_money(discount * net / subtotal)
            remaining -= share
            result[rate] = net - share
        return result

    def vat_by_rate(self) -> dict[Decimal, Decimal]:
        """VAT per rate, rounded to cents on the rate's discounted net."""
        return {rate: round_money(net * rate) for rate, net in self.net_by_rate().items()}

    def total(self) -> Decimal:
        """Gross total: discounted net plus VAT."""
        net = sum(self.net_by_rate().values(), Decimal("0.00"))
        vat = sum(self.vat_by_rate().values(), Decimal("0.00"))
        return net + vat
