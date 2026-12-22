"""Plain-text rendering of an invoice."""

from decimal import Decimal

from invoice.model import Invoice


def _percent(rate: Decimal) -> str:
    return format((rate * 100).normalize(), "f")


def render(invoice: Invoice) -> str:
    """Render the invoice as fixed-width plain text."""
    lines = [f"Invoice {invoice.number}", ""]
    for item in invoice.items:
        qty = format(item.quantity.normalize(), "f")
        lines.append(f"{item.description:<20} {qty:>4} x {item.unit_price:>8} = {item.net():>9}")
    lines.append("")
    lines.append(f"{'Subtotal':<20} {invoice.subtotal():>9}")
    if invoice.discount is not None:
        lines.append(f"{'Discount':<20} {-invoice.discount_amount():>9}")
    vat = invoice.vat_by_rate()
    for rate, net in invoice.net_by_rate().items():
        lines.append(f"{'Net ' + _percent(rate) + '%':<20} {net:>9}")
        lines.append(f"{'VAT ' + _percent(rate) + '%':<20} {vat[rate]:>9}")
    lines.append(f"{'Total':<20} {invoice.total():>9}")
    return "\n".join(lines) + "\n"
