"""A specification written by python-docx, so the reader is tested against a document written by a library and not only
against XML typed by hand: python3 make_real.py. The file it writes is checked in, so the tests need no python-docx."""
from docx import Document

doc = Document()
doc.add_paragraph("Wall types from the specification")
table = doc.add_table(rows=4, cols=5)
header = ["Code", "Name", "Exterior", "Fire rating", "Layers"]
for column, name in enumerate(header):
    table.cell(0, column).text = name
rows = [
    ["EXT-300", "External wall, 300", "Exterior", "EI 60", "15 plaster finish; 280 concrete structure; 15 plaster finish"],
    ["EXT-250", "External wall, 250", "Exterior", "", "15 plaster finish; 230 concrete structure; 15 plaster finish"],
    ["INT-120", "Partition, 120", "Interior", "EI 30", "15 plaster finish; 120 block structure; 15 plaster finish"],
]
for index, row in enumerate(rows, start=1):
    for column, text in enumerate(row):
        table.cell(index, column).text = text
# The rating of the two external walls is one cell over both of them, as Word writes a merged cell.
table.cell(1, 3).merge(table.cell(2, 3))
# A second table: a cell merged across two columns, under a row that leaves its first column empty.
notes = doc.add_table(rows=1, cols=3)
notes.cell(0, 1).merge(notes.cell(0, 2))
notes.cell(0, 1).text = "Merged across two columns"
doc.add_paragraph("Min exterior thickness: 200")
doc.save("word-spec.docx")

# A table whose header merges one cell across two columns the rows below keep apart: "Fire rating" over the rating and a
# column that holds nothing, which is how a real specification writes a rating and its qualifier.
merged = Document()
merged.add_paragraph("Wall types from the specification")
table = merged.add_table(rows=3, cols=6)
head = ["Code", "Name", "Exterior", "Fire rating", "", "Layers"]
for column, name in enumerate(head):
    table.cell(0, column).text = name
table.cell(0, 3).merge(table.cell(0, 4))
body = [
    ["EXT-300", "External wall, 300", "Exterior", "EI 60", "", "15 plaster finish; 280 concrete structure; 15 plaster finish"],
    ["INT-120", "Partition, 120", "Interior", "EI 30", "", "15 plaster finish; 120 block structure; 15 plaster finish"],
]
for index, row in enumerate(body, start=1):
    for column, text in enumerate(row):
        table.cell(index, column).text = text
merged.add_paragraph("Min exterior thickness: 200")
merged.save("word-merged-header.docx")
