// Prepares a DOCX, renders it, then numbers pages and (optionally) makes text editable.
var TEXT = /(<w:t(?: [^>]*)?(?:[^\/>])?>)([^<]*)(<\/w:t>)/g;
var BULLETS = { '\uF0B7': '\u2022', '\uF0D8': '\u27A2', '\uF0FC': '\u2713', '\uF0A7': '\u25AA', '\uF076': '\u2756', '\uF0E0': '\u2192' };

function fields(xml) {
  // Page numbers are stored as old text; mark them so each page gets its own.
  var mark = function (kind) { return kind === 'NUMPAGES' ? '\uE002' : '\uE001'; };
  xml = xml.replace(/(<w:instrText[^>]*>\s*(PAGE|NUMPAGES)\b[\s\S]*?w:fldCharType="separate"[\s\S]*?<w:t(?: [^>]*)?>)[^<]*/g,
    function (m, head, kind) { return head + mark(kind); });
  return xml.replace(/(<w:fldSimple [^>]*w:instr="\s*(PAGE|NUMPAGES)\b[^>]*>[\s\S]*?<w:t(?: [^>]*)?>)[^<]*/g,
    function (m, head, kind) { return head + mark(kind); });
}

function headerBoxes(xml) {
  // Drawing text boxes are not supported by the renderer, so show their text in the header.
  var boxes = [];
  xml = xml.replace(/<mc:Fallback>[\s\S]*?<\/mc:Fallback>/g, '');
  xml = xml.replace(/<mc:AlternateContent>[\s\S]*?<\/mc:AlternateContent>/g, function (block) {
    var found = block.match(/<w:txbxContent>([\s\S]*?)<\/w:txbxContent>/);
    if (!found) return block;
    boxes.push(found[1]);
    return '';
  });
  return xml.replace(/<\/w:(hdr|ftr)>/, function (end) { return boxes.join('') + end; });
}

async function prepare(bytes) {
  ZIP = await JSZip.loadAsync(bytes);
  var zip = await JSZip.loadAsync(bytes); // the edited copy used for display
  for (var name of Object.keys(zip.files)) {
    if (/^word\/(header|footer)\d*\.xml$/.test(name)) {
      zip.file(name, fields(headerBoxes(await zip.file(name).async('string'))));
    } else if (name === 'word/numbering.xml') {
      // Symbol-font bullets show as empty boxes without those fonts.
      var xml = await zip.file(name).async('string');
      xml = xml.replace(/<w:lvl [\s\S]*?<\/w:lvl>/g, function (level) {
        if (!/w:numFmt w:val="bullet"/.test(level)) return level;
        return level.replace(/<w:lvlText w:val="([^"]*)"/, function (m, t) {
          var c = t.indexOf('&#x') === 0 ? String.fromCharCode(parseInt(t.slice(3), 16)) : t;
          if (c >= '\uF000' && c <= '\uF0FF') c = BULLETS[c] || '\u2022';
          return '<w:lvlText w:val="' + c + '"';
        }).replace(/<w:rFonts [^>]*(Symbol|Wingdings)[^>]*\/>/g, '');
      });
      zip.file(name, xml);
    } else if (EDIT && name === 'word/document.xml') {
      var i = 0;
      var body = ORIGINAL = await zip.file(name).async('string');
      zip.file(name, body.replace(TEXT, function (m, open, text, close) {
        var n = i++;
        return n < 6000 ? open + String.fromCharCode(0xE100 + n) + text + close : m;
      }));
    }
  }
  return zip.generateAsync({ type: 'uint8array' });
}

function after(root) {
  var pages = root.querySelectorAll('section.docx');
  pages.forEach(function (page, index) {
    var walker = document.createTreeWalker(page, NodeFilter.SHOW_TEXT), nodes = [];
    while (walker.nextNode()) nodes.push(walker.currentNode);
    nodes.forEach(function (node) {
      var text = node.nodeValue.replace(/\uE001/g, index + 1).replace(/\uE002/g, pages.length);
      var code = text.charCodeAt(0);
      if (EDIT && code >= 0xE100 && code < 0xE100 + 6000) {
        var span = document.createElement('span');
        span.setAttribute('data-i', code - 0xE100);
        span.contentEditable = window.LOCKED ? 'false' : 'plaintext-only';
        span.textContent = text.slice(1);
        node.replaceWith(span);
      } else if (text !== node.nodeValue) node.nodeValue = text;
    });
  });
}

// Files without saved page breaks come out as one very long page, so split those.
function paginate(root) {
  root.querySelectorAll('section.docx').forEach(function (section) {
    var height = parseFloat(getComputedStyle(section).minHeight);
    var body = section.querySelector('article');
    if (!height || !body) return;
    var page = section, guard = 0;
    while (page.offsetHeight > height + 4 && guard++ < 500) {
      var content = page.querySelector('article'), items = Array.from(content.children);
      var bottom = page.getBoundingClientRect().top + page.getBoundingClientRect().height / page.offsetHeight *
        (height - parseFloat(getComputedStyle(page).paddingBottom));
      var cut = items.findIndex(function (e) { return e.getBoundingClientRect().bottom > bottom; });
      if (cut < 1) cut = 1;
      if (cut >= items.length) break;
      var next = page.cloneNode(true), rest = next.querySelector('article');
      rest.textContent = '';
      items.slice(cut).forEach(function (e) { rest.append(e); });
      page.after(next);
      page = next;
    }
  });
}

var ORIGINAL = '', current = null, styles = {};
var NS = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main';
var ORDER = ['rStyle', 'rFonts', 'b', 'bCs', 'i', 'iCs', 'caps', 'strike', 'color', 'sz', 'szCs', 'highlight', 'u', 'shd', 'vertAlign', 'lang'];
document.addEventListener('focusin', function (e) { current = e.target.closest('[data-i],[data-new]') || current; });

function format(kind) {
  if (!current || !current.hasAttribute('data-i')) return;
  var i = current.getAttribute('data-i'), css = { b: ['fontWeight', 'bold'], i: ['fontStyle', 'italic'], u: ['textDecoration', 'underline'] }[kind];
  styles[i] = styles[i] || {};
  var on = styles[i][kind] = !styles[i][kind];
  current.style[css[0]] = on ? css[1] : (kind === 'u' ? 'none' : 'normal');
}

function addParagraph() {
  var paragraph = current && current.closest('p');
  if (!paragraph) return;
  var fresh = paragraph.cloneNode(false), span = document.createElement('span');
  // Remember which original paragraph it follows.
  var anchor = paragraph.getAttribute('data-after') || paragraph.querySelector('[data-i]').getAttribute('data-i');
  fresh.setAttribute('data-after', anchor);
  span.setAttribute('data-new', '1');
  span.contentEditable = 'plaintext-only';
  span.textContent = 'New text';
  fresh.append(span);
  paragraph.after(fresh);
  span.focus();
}

var ZIP = null, added = [];
function insertAfterCurrent(node) {
  var p = current && current.closest('p');
  var after = p && (p.getAttribute('data-after') || (p.querySelector('[data-i]') || { getAttribute: function () {} }).getAttribute('data-i'));
  if (!p || after == null) return false;
  added.push({ after: after, node: node });
  p.after(node);
  return true;
}

function addTable() {
  var table = document.createElement('table');
  table.style.cssText = 'border-collapse:collapse;width:100%';
  for (var r = 0; r < 3; r++) {
    var row = table.insertRow();
    for (var c = 0; c < 3; c++) {
      var cell = row.insertCell();
      cell.style.border = '1px solid #000';
      cell.contentEditable = 'plaintext-only';
    }
  }
  insertAfterCurrent(table);
}

function addPicture() {
  var input = document.createElement('input');
  input.type = 'file';
  input.accept = 'image/png,image/jpeg';
  input.onchange = function () {
    var reader = new FileReader();
    reader.onload = function () {
      var image = new Image();
      image.onload = function () { image.style.maxWidth = '100%'; insertAfterCurrent(image); };
      image.src = reader.result;
    };
    reader.readAsDataURL(input.files[0]);
  };
  input.click();
}

function escapeXml(s) { return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;'); }

function tableXml(table) {
  var side = function (n) { return '<w:' + n + ' w:val="single" w:sz="4" w:color="000000"/>'; };
  return '<w:tbl xmlns:w="' + NS + '"><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:tblBorders>' +
    ['top', 'left', 'bottom', 'right', 'insideH', 'insideV'].map(side).join('') + '</w:tblBorders></w:tblPr><w:tblGrid>' +
    '<w:gridCol/><w:gridCol/><w:gridCol/></w:tblGrid>' + Array.from(table.rows).map(function (row) {
      return '<w:tr>' + Array.from(row.cells).map(function (cell) {
        return '<w:tc><w:p><w:r><w:t xml:space="preserve">' + escapeXml(cell.textContent) + '</w:t></w:r></w:p></w:tc>';
      }).join('') + '</w:tr>';
    }).join('') + '</w:tbl>';
}

async function pictureXml(image, n) {
  var type = image.src.indexOf('data:image/png') === 0 ? 'png' : 'jpeg', name = 'media/docsy' + Date.now() + n + '.' + type;
  var id = 'rIdDocsy' + Date.now() + n;
  ZIP.file('word/' + name, image.src.split(',')[1], { base64: true, createFolders: false });
  var rels = 'word/_rels/document.xml.rels';
  var old = ZIP.file(rels) ? await ZIP.file(rels).async('string') :
    '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"></Relationships>';
  ZIP.file(rels, old.replace('</Relationships>', '<Relationship Id="' + id + '" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="' + name + '"/></Relationships>'));
  var types = await ZIP.file('[Content_Types].xml').async('string');
  if (types.indexOf('Extension="' + type + '"') < 0)
    ZIP.file('[Content_Types].xml', types.replace('</Types>', '<Default Extension="' + type + '" ContentType="image/' + type + '"/></Types>'));
  // At most six inches wide, keeping the shape.
  var width = Math.min(image.naturalWidth * 9525, 5486400);
  var size = 'cx="' + Math.round(width) + '" cy="' + Math.round(width * image.naturalHeight / image.naturalWidth) + '"';
  return '<w:p xmlns:w="' + NS + '" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" ' +
    'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" ' +
    'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:r><w:drawing><wp:inline><wp:extent ' + size + '/>' +
    '<wp:docPr id="' + (9000 + n) + '" name="Picture ' + n + '"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">' +
    '<pic:pic><pic:nvPicPr><pic:cNvPr id="0" name="p"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="' + id + '"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>' +
    '<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext ' + size + '/></a:xfrm><a:prstGeom prst="rect"/></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>';
}

async function build() {
  window.RESULT = null;
  window.KEEP = true;
  var xml = new DOMParser().parseFromString(collect(), 'application/xml');
  window.KEEP = false;
  var texts = Array.from(new DOMParser().parseFromString(ORIGINAL, 'application/xml').getElementsByTagNameNS(NS, 't'));
  var edited = Array.from(xml.getElementsByTagNameNS(NS, 't'));
  // New paragraphs shift positions, so find each anchor by counting only original pieces.
  var anchors = edited.filter(function (t) { return !t.hasAttribute('data-new'); });
  for (var n = added.length - 1; n >= 0; n--) {
    var t = anchors[added[n].after];
    while (t && t.localName !== 'p') t = t.parentNode;
    if (!t || !added[n].node.isConnected) continue;
    var source = added[n].node.tagName === 'TABLE' ? tableXml(added[n].node) : await pictureXml(added[n].node, n);
    var node = xml.importNode(new DOMParser().parseFromString(source, 'application/xml').documentElement, true);
    t.parentNode.insertBefore(node, t.nextSibling);
  }
  // Word needs a paragraph between a table and the end of a cell or document.
  Array.from(xml.getElementsByTagNameNS(NS, 'tbl')).forEach(function (table) {
    var next = table.nextSibling;
    if (!next || next.localName === 'sectPr') table.parentNode.insertBefore(xml.createElementNS(NS, 'w:p'), next);
  });
  ZIP.file('word/document.xml', new XMLSerializer().serializeToString(xml).replace(/ data-new="1"/g, ''));
  window.RESULT = await ZIP.generateAsync({ type: 'base64', compression: 'DEFLATE' });
  return window.RESULT;
}

function child(parent, name) { return Array.from(parent.childNodes).find(function (n) { return n.localName === name; }); }

function collect() {
  var xml = new DOMParser().parseFromString(ORIGINAL, 'application/xml');
  var texts = Array.from(xml.getElementsByTagNameNS(NS, 't'));
  document.querySelectorAll('[data-i]').forEach(function (s) {
    var t = texts[s.getAttribute('data-i')];
    if (!t) return;
    t.textContent = s.textContent;
    t.setAttributeNS('http://www.w3.org/XML/1998/namespace', 'xml:space', 'preserve');
  });
  Object.keys(styles).forEach(function (i) {
    var run = texts[i] && texts[i].parentNode;
    if (!run) return;
    var props = child(run, 'rPr') || run.insertBefore(xml.createElementNS(NS, 'w:rPr'), run.firstChild);
    Object.keys(styles[i]).forEach(function (kind) {
      var old = child(props, kind);
      if (old) props.removeChild(old);
      var node = xml.createElementNS(NS, 'w:' + kind);
      var value = styles[i][kind] ? (kind === 'u' ? 'single' : '1') : (kind === 'u' ? 'none' : '0');
      node.setAttributeNS(NS, 'w:val', value);
      var later = Array.from(props.childNodes).find(function (n) { return ORDER.indexOf(n.localName) > ORDER.indexOf(kind); });
      props.insertBefore(node, later || null);
    });
  });
  // Last first, so several new paragraphs after one place keep their order.
  Array.from(document.querySelectorAll('[data-new]')).reverse().forEach(function (s) {
    var t = texts[s.closest('p').getAttribute('data-after')];
    var p = t;
    while (p && p.localName !== 'p') p = p.parentNode;
    if (!p) return;
    var fresh = xml.createElementNS(NS, 'w:p'), run = xml.createElementNS(NS, 'w:r'), text = xml.createElementNS(NS, 'w:t');
    var pPr = child(p, 'pPr'), rPr = child(t.parentNode, 'rPr');
    if (pPr) {
      var copy = pPr.cloneNode(true), section = child(copy, 'sectPr');
      if (section) copy.removeChild(section);
      fresh.appendChild(copy);
    }
    if (rPr) run.appendChild(rPr.cloneNode(true));
    text.textContent = s.textContent;
    text.setAttribute('data-new', '1');
    text.setAttributeNS('http://www.w3.org/XML/1998/namespace', 'xml:space', 'preserve');
    run.appendChild(text);
    fresh.appendChild(run);
    p.parentNode.insertBefore(fresh, p.nextSibling);
  });
  return new XMLSerializer().serializeToString(xml).replace(/ data-new="1"/g, window.KEEP ? ' data-new="1"' : '');
}


(async function () {
  try {
    await Promise.all(Array.from(document.fonts).map(function (f) { return f.load().catch(function () {}); }));
    var root = document.getElementById('page');
    var data = Uint8Array.from(atob(DATA), function (c) { return c.charCodeAt(0); });
    DATA = null;
    await docx.renderAsync(await prepare(data), root, null, { inWrapper: true, breakPages: true,
      ignoreLastRenderedPageBreak: false, renderHeaders: true, renderFooters: true, renderFootnotes: true,
      experimental: true, useBase64URL: true });
    // Tab stops are placed shortly after rendering, so number and edit after that.
    setTimeout(function () { paginate(root); after(root); }, 900);
  } catch (e) {
    document.body.textContent = 'Cannot show this document: ' + e.message;
  }
})();
