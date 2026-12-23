import assert from 'node:assert/strict';
import { test } from 'node:test';
import { findFunctionSpan, readRustSource } from './rust-function-span.mjs';

const span = (lines, line, eol = '\n') => findFunctionSpan(readRustSource(lines.join(eol)), line);

test('ends at the closing brace, with braces in literals and comments ignored', () => {
  const lines = [
    'pub fn a<\'x>(s: &\'x str, b: [u8; 2]) -> Result<(), String> {',
    '    let c = \'{\'; let d = \'\\\'\'; let e = "}} \\" {";',
    '    let r = r#"} " {"#; /* } /* } */ } */ // }',
    '    if s.is_empty() { return Ok(()); }',
    '    Ok(())',
    '}',
    '',
    'fn b() {}',
  ];
  assert.deepEqual(span(lines, 1), { start: 1, end: 6 });
  assert.deepEqual(span(lines, 1, '\r\n'), { start: 1, end: 6 });
  assert.deepEqual(span(lines, 8), { start: 8, end: 8 });
});

test('starts at its own attributes and doc comment', () => {
  const lines = [
    'const X: [u8; 1] = [0];',
    '',
    '/// Doc',
    '#[cfg(any(',
    '    windows,',
    '))]',
    '#[inline]',
    'fn a(',
    '    x: u8,',
    ') where',
    '    u8: Copy,',
    '{',
    '}',
  ];
  assert.deepEqual(span(lines, 8), { start: 3, end: 13 });
});

test('handles a declaration without a body and rejects incomplete source', () => {
  assert.deepEqual(span(['trait T {', '    fn a(&self) -> [u8; 4];', '}'], 2), { start: 2, end: 2 });
  assert.equal(span(['fn a() {', '    work();'], 1), null);
  assert.equal(span(['let x = 1;'], 1), null);
  assert.equal(findFunctionSpan(null, 1), null);
});
