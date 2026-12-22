from decimal import Decimal as D

from invoice import Discount, Invoice, LineItem, render


def test_render_empty():
    assert render(Invoice("E-1")) == (
        "Invoice E-1\n"
        "\n"
        "\n"
        "Subtotal                  0.00\n"
        "Total                     0.00\n"
    )


def test_render_with_discount():
    inv = Invoice(
        "2024-001",
        [LineItem("Widget", D("2"), D("10.00"), D("0.19"))],
        Discount("fixed", D("5")),
    )
    assert render(inv) == (
        "Invoice 2024-001\n"
        "\n"
        "Widget                  2 x    10.00 =     20.00\n"
        "\n"
        "Subtotal                 20.00\n"
        "Discount                 -5.00\n"
        "Net 19%                  15.00\n"
        "VAT 19%                   2.85\n"
        "Total                    17.85\n"
    )


def test_render_lists_each_rate():
    inv = Invoice(
        "3",
        [
            LineItem("Book", D("1"), D("10.00"), D("0.07")),
            LineItem("Pen", D("1"), D("10.00"), D("0.19")),
        ],
    )
    text = render(inv)
    assert "VAT 7%" in text and "VAT 19%" in text
