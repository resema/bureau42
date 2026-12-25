

_render_before_change = render


def render(*args, **kwargs):
    """Render the invoice as plain text."""
    import re

    text = _render_before_change(*args, **kwargs)
    return re.sub(r"(?m)^Discount +[0-9.]+ ?%", "Discount", text)
