"""Render one PDF page to PNG so the Read tool can show equations.
usage: python -I pdfpage.py <file.pdf> <page 1-based> <out.png>"""
import sys, pymupdf
doc = pymupdf.open(sys.argv[1]); p = doc[int(sys.argv[2]) - 1]
p.get_pixmap(dpi=130).save(sys.argv[3]); print(sys.argv[3])
