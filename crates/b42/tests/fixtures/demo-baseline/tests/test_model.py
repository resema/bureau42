from decimal import Decimal as D

import pytest

from invoice import Discount, Invoice, LineItem, round_money


def item(qty="1", price="10.00", rate="0.19", desc="Widget"):
    return LineItem(desc, D(qty), D(price), D(rate))


def test_round_money_half_up():
    assert round_money(D("2.675")) == D("2.68")
    assert round_money(D("0.015")) == D("0.02")


def test_round_money_below_half():
    assert round_money(D("2.674")) == D("2.67")


def test_line_net():
    assert item("3", "4.50").net() == D("13.50")


def test_line_net_zero_quantity():
    assert item("0", "4.50").net() == D("0.00")


def test_line_net_rounds_to_cents():
    assert item("0.5", "0.35").net() == D("0.18")


def test_empty_invoice():
    inv = Invoice("1")
    assert inv.subtotal() == D("0.00")
    assert inv.total() == D("0.00")
    assert inv.net_by_rate() == {}


def test_subtotal_sums_lines():
    inv = Invoice("1", [item("2", "10.00"), item("1", "5.25")])
    assert inv.subtotal() == D("25.25")


def test_vat_single_rate():
    inv = Invoice("1", [item("2", "10.00")])
    assert inv.vat_by_rate() == {D("0.19"): D("3.80")}
    assert inv.total() == D("23.80")


def test_vat_rounds_half_up():
    inv = Invoice("1", [item("1", "0.15", "0.10")])
    assert inv.vat_by_rate() == {D("0.10"): D("0.02")}


def test_vat_per_rate():
    inv = Invoice("1", [item("1", "100.00", "0.19"), item("1", "50.00", "0.07")])
    assert inv.vat_by_rate() == {D("0.07"): D("3.50"), D("0.19"): D("19.00")}
    assert inv.total() == D("172.50")


def test_percent_discount():
    inv = Invoice("1", [item("1", "100.00")], Discount("percent", D("10")))
    assert inv.discount_amount() == D("10.00")
    assert inv.total() == D("107.10")


def test_fixed_discount():
    inv = Invoice("1", [item("1", "100.00")], Discount("fixed", D("20")))
    assert inv.net_by_rate() == {D("0.19"): D("80.00")}
    assert inv.total() == D("95.20")


def test_percent_discount_over_two_rates():
    inv = Invoice(
        "1",
        [item("1", "100.00", "0.19"), item("1", "100.00", "0.07")],
        Discount("percent", D("50")),
    )
    assert inv.net_by_rate() == {D("0.07"): D("50.00"), D("0.19"): D("50.00")}
    assert inv.total() == D("113.00")


def test_discount_larger_than_subtotal_is_error():
    inv = Invoice("1", [item("1", "10.00")], Discount("fixed", D("10.01")))
    with pytest.raises(ValueError):
        inv.total()


def test_discount_equal_to_subtotal_gives_zero():
    inv = Invoice("1", [item("1", "10.00")], Discount("percent", D("100")))
    assert inv.total() == D("0.00")
