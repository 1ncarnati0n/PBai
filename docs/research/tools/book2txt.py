"""Convert one EPUB (already unzipped into its own dir) or one PDF into plain text.

usage:
  python -I book2txt.py epub <unzipped_dir> <out.txt>
  python -I book2txt.py pdf  <file.pdf>     <out.txt>

EPUB: follows the OPF spine order, writes '=== <file> ===' before each document.
PDF: writes '[p. N]' before each page (N = physical page index, 1-based).
"""
import html.parser
import os
import posixpath
import sys
import xml.etree.ElementTree as ET

BLOCK = {"p", "div", "br", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6",
         "section", "blockquote", "pre", "table", "figcaption", "dt", "dd"}
SKIP = {"script", "style", "head"}


class Text(html.parser.HTMLParser):
    def __init__(self, imgdir=None):
        super().__init__(convert_charrefs=True)
        self.out, self.skip, self.imgdir = [], 0, imgdir

    def handle_starttag(self, tag, attrs):
        if tag in SKIP:
            self.skip += 1
        elif tag == "img" and self.imgdir and not self.skip:
            src = dict(attrs).get("src", "")
            self.out.append(f" [img: {os.path.normpath(os.path.join(self.imgdir, src))}] ")
        elif tag in ("h1", "h2", "h3", "h4"):
            self.out.append("\n\n## ")
        elif tag in BLOCK:
            self.out.append("\n")

    def handle_endtag(self, tag):
        if tag in SKIP:
            self.skip = max(0, self.skip - 1)
        elif tag in BLOCK:
            self.out.append("\n")

    def handle_data(self, data):
        if not self.skip:
            self.out.append(data)

    def text(self):
        lines = [" ".join(l.split()) for l in "".join(self.out).splitlines()]
        res, blank = [], False
        for l in lines:
            if l:
                res.append(l)
                blank = False
            elif not blank:
                res.append("")
                blank = True
        return "\n".join(res).strip()


def epub(root, out):
    ns = {"c": "urn:oasis:names:tc:opendocument:xmlns:container",
          "o": "http://www.idpf.org/2007/opf"}
    cont = ET.parse(os.path.join(root, "META-INF", "container.xml"))
    opf_rel = cont.find(".//c:rootfile", ns).get("full-path")
    opf = ET.parse(os.path.join(root, opf_rel))
    base = posixpath.dirname(opf_rel)
    items = {i.get("id"): i.get("href") for i in opf.find("o:manifest", ns)}
    real_root = os.path.realpath(root)
    with open(out, "w", encoding="utf-8") as f:
        for ref in opf.find("o:spine", ns):
            href = items.get(ref.get("idref"))
            if not href:
                continue
            path = os.path.realpath(os.path.join(root, posixpath.normpath(posixpath.join(base, href.split("#")[0]))))
            if not path.startswith(real_root + os.sep) or not os.path.isfile(path):
                continue
            p = Text(os.path.dirname(path) if os.environ.get("IMG") else None)
            with open(path, encoding="utf-8", errors="replace") as h:
                p.feed(h.read())
            t = p.text()
            if t:
                f.write(f"\n\n=== {href} ===\n\n{t}\n")


def pdf(path, out):
    import pypdf
    r = pypdf.PdfReader(path)
    with open(out, "w", encoding="utf-8") as f:
        for i, page in enumerate(r.pages, 1):
            f.write(f"\n\n[p. {i}]\n\n{page.extract_text() or ''}\n")


if __name__ == "__main__":
    kind, src, dst = sys.argv[1:4]
    (epub if kind == "epub" else pdf)(src, dst)
