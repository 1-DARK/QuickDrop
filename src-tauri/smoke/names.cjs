// receiver.js and the Rust app must clean names identically.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const source = fs.readFileSync(path.join(__dirname, '../../docs/receive/receiver.js'), 'utf8')
const table = /const extensions = \[[\s\S]*?\]\n/.exec(source)[0]
const names = /\/\/ <names>[\s\S]*?\/\/ <\/names>/.exec(source)[0]
const cleanName = new Function(`${table}\n${names}\nreturn cleanName`)()
const cases = JSON.parse(fs.readFileSync(path.join(__dirname, '../tests/fixtures/filenames.json'), 'utf8'))
assert(cases.length > 20)
for (const { raw, ext, expected } of cases) {
  assert.equal(cleanName(raw, ext), expected, JSON.stringify(raw))
  if (expected) assert.equal(cleanName(expected, ext), expected, 'idempotent ' + expected)
}
// The receiver's kind 2 extension is jpeg; a desktop-provided .jpg name must survive.
assert.equal(cleanName('Holiday.jpg', 'jpeg'), 'Holiday.jpg')
assert.equal(cleanName('Holiday.png', 'jpeg'), 'Holiday.jpeg')
console.log(`${cases.length} filename cases match the desktop rules`)
