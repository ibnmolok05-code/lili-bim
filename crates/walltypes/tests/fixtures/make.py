"""The two Word documents the reader's tests read, written here so they can be made again: python3 make.py."""
import zipfile
from xml.sax.saxutils import escape

CONTENT = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:r><w:t>Wall types from the specification</w:t></w:r></w:p>
<w:tbl>
<w:tr><w:tc><w:p><w:r><w:t>Code</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Name</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Exterior</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Fire rating</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Layers</w:t></w:r></w:p></w:tc></w:tr>
{rows}
</w:tbl>
<w:p><w:r><w:t>Min exterior thickness: 200</w:t></w:r></w:p>
<w:p><w:r><w:t>Fire rating parameter: FireRating</w:t></w:r></w:p>
</w:body></w:document>
"""

ROWS = [
    ["EXT-300", "External wall, 300", "Exterior", "EI 60", "15 plaster finish; 300 concrete structure; 15 plaster finish"],
    ["INT-120", "Partition, 120", "Interior", "EI 30", "15 plaster finish; 120 block structure; 15 plaster finish"],
]

def row(cells):
    return "<w:tr>" + "".join(
        "<w:tc><w:p><w:r><w:t xml:space=\"preserve\">%s</w:t></w:r></w:p></w:tc>" % escape(c) for c in cells
    ) + "</w:tr>"

def write(path, entries):
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        for name, body in entries:
            z.writestr(name, body)

write("spec.docx", [("[Content_Types].xml", "<?xml version=\"1.0\"?><Types/>"),
                    ("word/document.xml", CONTENT.format(rows="\n".join(row(r) for r in ROWS)))])
write("not-a-spec.docx", [("[Content_Types].xml", "<?xml version=\"1.0\"?><Types/>"),
                          ("word/styles.xml", "<?xml version=\"1.0\"?><styles/>")])


# A specification written the way Word writes a real one: a cell merged down over two rows, and a second table whose row
# starts one column in and spans two. The first table's rating cell is merged, so the second assembly has no rating text of
# its own and the reader has to give it the one above.
MERGED = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:r><w:t>Wall types from the specification</w:t></w:r></w:p>
<w:tbl>
<w:tr><w:tc><w:p><w:r><w:t>Code</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Name</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Exterior</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Fire rating</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Layers</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>EXT-300</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>External wall, 300</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Exterior</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>EI 60</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>15 plaster finish; 280 concrete structure; 15 plaster finish</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>EXT-250</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>External wall, 250</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Exterior</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>15 plaster finish; 230 concrete structure; 15 plaster finish</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>INT-120</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Partition, 120</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Interior</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>EI 30</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>15 plaster finish; 120 block structure; 15 plaster finish</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>
<w:tbl>
<w:tr><w:trPr><w:gridBefore w:val="1"/></w:trPr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Merged across two columns</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Note</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>
</w:body></w:document>
"""

write("merged.docx", [("[Content_Types].xml", "<?xml version=\"1.0\"?><Types/>"),
                      ("word/document.xml", MERGED)])
