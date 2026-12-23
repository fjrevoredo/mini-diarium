// Finds the source lines of a Rust function. cargo-crap reports only the line of `fn`.

// Order matters: comments and strings first, then a character literal. A lifetime has no closing
// quote, so it does not match.
const TOKEN_RE =
  /\/\/[^\n]*|\/\*|\b(?:br|cr|r)(#*)"[\s\S]*?"\1|"(?:\\[\s\S]|[^"\\])*"|'(?:\\(?:u\{[^}]*\}|x[0-9a-fA-F]{2}|[^\n])|[^'\\\n])'/g;

const blank = (text) => text.replace(/[^\n]/g, ' ');

/** Replaces comments, strings and character literals with spaces. Line numbers stay the same. */
function maskLiterals(source) {
  let masked = '';
  let position = 0;
  TOKEN_RE.lastIndex = 0;
  for (let match = TOKEN_RE.exec(source); match; match = TOKEN_RE.exec(source)) {
    let end = TOKEN_RE.lastIndex;
    if (match[0] === '/*') {
      // Rust block comments nest.
      const edge = /\/\*|\*\//g;
      edge.lastIndex = end;
      let depth = 1;
      while (depth > 0) {
        const next = edge.exec(source);
        if (!next) break;
        depth += next[0] === '/*' ? 1 : -1;
      }
      end = depth === 0 ? edge.lastIndex : source.length;
      TOKEN_RE.lastIndex = end;
    }
    masked += source.slice(position, match.index) + blank(source.slice(match.index, end));
    position = end;
  }
  return masked + source.slice(position);
}

export function readRustSource(text) {
  const source = text.replaceAll('\r\n', '\n');
  return { lines: source.split('\n'), code: maskLiterals(source).split('\n') };
}

/** First line of the attributes and comments directly above `line`. */
function leadingStart({ lines, code }, line) {
  let start = line;
  while (start > 1) {
    const above = start - 1;
    const text = lines[above - 1].trim();
    if (text.startsWith('#[') || (text && !code[above - 1].trim())) {
      start = above; // an attribute, or a line that holds only a comment
      continue;
    }
    // The last line of an attribute that has more than one line.
    if (!code[above - 1].trimEnd().endsWith(']')) break;
    let open = above;
    while (open > 1 && !/^\s*#\[/.test(code[open - 1]) && !/[;{}]\s*$/.test(code[open - 1])) open--;
    if (!/^\s*#\[/.test(code[open - 1])) break;
    start = open;
  }
  return start;
}

/**
 * Returns the 1-based inclusive lines of the function that starts at `line`, with its attributes
 * and doc comment, or null if the source does not show a complete function there.
 */
export function findFunctionSpan(source, line) {
  if (!source || !/\bfn\b/.test(source.code[line - 1] ?? '')) return null;
  const closers = [];
  let inBody = false;
  for (let i = line - 1; i < source.code.length; i++) {
    const from = i === line - 1 ? source.code[i].search(/\bfn\b/) : 0;
    for (const char of source.code[i].slice(from)) {
      if ('([{'.includes(char)) {
        if (char === '{' && closers.length === 0) inBody = true;
        closers.push({ '(': ')', '[': ']', '{': '}' }[char]);
      } else if (')]}'.includes(char)) {
        if (closers.pop() !== char) return null;
        if (inBody && closers.length === 0) return { start: leadingStart(source, line), end: i + 1 };
      } else if (char === ';' && closers.length === 0) {
        return { start: leadingStart(source, line), end: i + 1 }; // a declaration without a body
      }
    }
  }
  return null;
}
