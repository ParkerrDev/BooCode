import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'
import assert from 'node:assert/strict'
const path = new URL('./parkerrdev.omarchycode/',import.meta.url)
const {parse,highest,panel,refreshAfter} = runInNewContext(readFileSync(new URL('Usage.js',path),'utf8')+'\n;({parse, highest, panel, refreshAfter})')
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

const recent = parse(JSON.stringify([{name:'A',usage_status:'Stale'},{name:'B',peak:0,valid_until:102},{name:'C',peak:78,valid_until:112}]))
assert.equal(highest(recent),78)
assert.equal(recent[0].usage,"Stale")
assert.equal(refreshAfter(recent,100000),2000)
assert.equal(refreshAfter(recent.slice(0,1),100000),null)
assert.equal(refreshAfter(recent,102100),1)

const {details, total, plain, logo, duration, resetResult} = runInNewContext(
  readFileSync(new URL('Usage.js',path),'utf8')+'\n;({details,total,plain,logo,duration,resetResult})')
const stamp = '2026-11-26T12:00:00Z'
const day = Date.parse(stamp)
const row = (label,used,resets_at=stamp) => ({label,used,credit:false,resets_at})
const data = details({today:{tokens:934,stamp},limits:[
  row('Session (5-hour)',0),row('Weekly (7-day)',35),row('Fable Weekly',57),
  row('Model Weekly',41,'2026-12-03T12:00:00Z'), {credit:true,label:'1 free reset'},
  row('Invalid',101,'invalid')
]})
assert.deepEqual(Array.from(data.windows,w=>w.title),['Session','Weekly','Model Weekly'])
assert.equal(data.windows[1].markers[0].percent,0.57)
assert.equal(data.credits.label,'1 free reset')
assert.equal(total([data],day),934)
assert.equal(total([data],day+86400000),null)
assert.equal(duration(day+167*3600000,day,String),'6d 23h')
assert.equal(duration(day+37*60000,day,String),'37m')
assert.equal(logo('../../etc',false),'')
assert.equal(logo('codex',true),'codex-light.svg')
assert.ok(!plain(html).includes('<'))
const offer = {outcome:'review',review:'123.'+'f'.repeat(64),account:'person@example.org',available:1}
assert.equal(resetResult(JSON.stringify(offer),false).outcome,'review')
assert.equal(resetResult(JSON.stringify({...offer,expires:day / 1000}),false).expires,day)
assert.equal(resetResult(JSON.stringify({...offer,expires:"no date"}),false).expires,null)
assert.equal(resetResult(JSON.stringify(offer),true).outcome,'uncertain')
assert.equal(resetResult(JSON.stringify({...offer,review:'bad'}),false).outcome,'failed')
assert.equal(resetResult('{"outcome":"reset"}',false).outcome,'failed')
assert.equal(resetResult('{"outcome":"reset"}',true).outcome,'reset')
assert.equal(resetResult('',true).outcome,'uncertain')
