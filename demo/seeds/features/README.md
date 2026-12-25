# Prepared feature ideas for bureau42-demo

`b42 demo seed-feature <n>` files idea `n` as a GitHub issue labelled `feature`.
The first line of the file is the issue title. The rest is the issue body. Each
idea ends with an **Acceptance demo** that a test can check. Every idea is
small: one module, one function or one printed line.

| n | Title | Acceptance demo in short |
| --- | --- | --- |
| 1 | Add a gift wrapping fee to an invoice | 10.00 item plus 2.00 fee, both at 19%, totals 14.28; a "Gift wrapping" line shows 2.00 |
| 2 | Work out the VAT inside a gross price | 119.00 at 0.19 gives net 100.00 and VAT 19.00; 10.00 at 0.07 gives 9.35 and 0.65 |
| 3 | Show the percentage on a percent discount line | 10% off 50.00 prints "Discount 10%" with -5.00; a fixed discount keeps "Discount" |
| 4 | Payment terms on an invoice: due date and early payment discount | 10.00 at 19% issued 2027-01-04, 14 days, 2% within 7 days: "Pay by" 2027-01-18; "Early payment" 2027-01-11 with 11.66; total stays 11.90 |
| 5 | Export an invoice as CSV, count its items on the printout, reject impossible VAT rates | three separate parts in three files: `export.py`, `render.py`, `model.py`; Widget 2 x 10.00 at 0.19 exports "Widget,2,10.00,0.19,20.00"; "Items: 3" under the heading; VAT rate 19 refused |

`b42 demo seed-milestone` files ideas 2 and 3 together as the features of one
milestone (the G4 bar run). `b42 demo break` later takes the percentage of idea
3 off the discount line again (`demo/seeds/break-render.py`); see "B8: the run"
in the G4 design.
