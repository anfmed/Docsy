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
  var zip = await JSZip.loadAsync(bytes);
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
      var body = await zip.file(name).async('string');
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
        span.contentEditable = 'plaintext-only';
        span.textContent = text.slice(1);
        node.replaceWith(span);
      } else if (text !== node.nodeValue) node.nodeValue = text;
    });
  });
}

function collect() {
  var changes = {};
  document.querySelectorAll('[data-i]').forEach(function (s) { changes[s.getAttribute('data-i')] = s.textContent; });
  return changes;
}

(async function () {
  try {
    await Promise.all(Array.from(document.fonts).map(function (f) { return f.load().catch(function () {}); }));
    var root = document.getElementById('page');
    var data = Uint8Array.from(atob(DATA), function (c) { return c.charCodeAt(0); });
    await docx.renderAsync(await prepare(data), root, null, { inWrapper: true, breakPages: true,
      ignoreLastRenderedPageBreak: false, renderHeaders: true, renderFooters: true, renderFootnotes: true,
      experimental: true, useBase64URL: true });
    // Tab stops are placed shortly after rendering, so number and edit after that.
    setTimeout(function () { after(root); }, 900);
  } catch (e) {
    document.body.textContent = 'Cannot show this document: ' + e.message;
  }
})();
