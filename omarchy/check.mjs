import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'
import assert from 'node:assert/strict'
const path = new URL('./parkerrdev.omarchycode/',import.meta.url)
const {parse,highest,panel} = runInNewContext(readFileSync(new URL('Usage.js',path),'utf8')+'\n;({parse, highest, panel})')
const html = '<img src="https://example.invalid/">'
const list = parse(JSON.stringify([{name:html,peak:104,usage:html},{name:'Local',peak:25}]))
assert.equal(highest(list),25)
assert.equal(highest(parse('[{"name":"Local"}]')),null)
assert.equal(parse('oops'),null)
assert.equal(parse(JSON.stringify(Array(65).fill({name:"a"}))),null)
const view = readFileSync(new URL('BarWidget.qml',path),'utf8')
assert.match(view,/textFormat: Text.PlainText/)
assert.match(view,/tooltipText: strings.t\("usage"\)/)
assert.doesNotMatch(view,/tooltipText:.*modelData/)
assert.equal(panel('{"files":["https://example.invalid/"],"profiles":[]}').profiles,null)
assert.equal(panel('{"files":["/tmp/usage.json"],"profiles":[{"name":"Demo"}]}').profiles[0].name,"Demo")
