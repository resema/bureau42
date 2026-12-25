Export an invoice as CSV, count its items on the printout, reject impossible VAT rates
Our accountant wants three small things around invoices, and none of them depends on the others.

First, an export. Please add a function that writes an invoice as CSV text, in a new module of its own. The first line is the header "description,quantity,unit_price,vat_rate,net". Then one line per item, in the order of the invoice, with the net amount of that item in cents.

Second, the printout. Please add one line "Items: 3" (with the real number) right under the "Invoice" heading line. An invoice without items shows "Items: 0".

Third, a check. A VAT rate is a fraction, so 0.19 means 19%. Someone typed 19 once and the invoice charged 1900% VAT. Please refuse a line item whose VAT rate is below 0 or above 1, with a clear error message.

**Acceptance demo:** An invoice with one item "Widget", quantity 2, unit price 10.00, VAT rate 0.19 exports as the header line followed by the line "Widget,2,10.00,0.19,20.00". The printout of an invoice with three items has the line "Items: 3" right after the "Invoice" line, and the printout of an invoice without items has "Items: 0". A line item with VAT rate 19 is refused with an error, and one with VAT rate 0 or 1 is accepted.
