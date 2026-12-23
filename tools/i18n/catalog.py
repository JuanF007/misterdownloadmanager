"""The app's catalogs (i18n/<code>.tsv, craft-i18n's format) read with their flags and lines.

A row is a person's unless a `#, machine` line stands above it. A `#, fuzzy` line marks a person's
row to look at again: still a person's, so translate.py keeps it and its flag.
"""


def tsv_esc(s):
    return s.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n")


def tsv_unesc(s):
    out, i = [], 0
    while i < len(s):
        if s[i] == "\\" and i + 1 < len(s):
            out.append({"n": "\n", "t": "\t", "\\": "\\"}.get(s[i + 1], s[i + 1]))
            i += 2
        else:
            out.append(s[i])
            i += 1
    return "".join(out)


class Catalog:
    """A catalog's lines, kept as they are, and its rows: {(context, source): row}. A row is a dict:
    line (its index), cols (its three columns as written), text (the translation), flag
    ("machine", "fuzzy" or None: the `#, ...` line since the row before, as translate.py and
    reviewed_guard.py read it), flag_line, start (the first of the comment lines right above it)."""

    def __init__(self, text):
        self.lines = text.split("\n")
        self.rows, self.order = {}, []
        flag, flag_line = None, None
        for i, line in enumerate(self.lines):
            if line.startswith("#, machine"):
                flag, flag_line = "machine", i
                continue
            if line.startswith("#, fuzzy") and flag != "machine":
                flag, flag_line = "fuzzy", i
                continue
            if line.startswith("#") or not line.strip():
                continue
            cols = line.split("\t")
            if len(cols) == 3:
                start = i
                while start > 0 and self.lines[start - 1].startswith(("#.", "#,")):
                    start -= 1
                key = (tsv_unesc(cols[0]), tsv_unesc(cols[1]))
                if key not in self.rows:
                    self.rows[key] = {"line": i, "cols": cols, "text": tsv_unesc(cols[2]),
                                      "flag": flag, "flag_line": flag_line, "start": start}
                    self.order.append(key)
            flag, flag_line = None, None

    def text(self):
        return "\n".join(self.lines)
