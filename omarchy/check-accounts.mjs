import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { runInNewContext } from 'node:vm'

const app = resolve(process.argv[2])
const source = readFileSync(new URL('./parkerrdev.omarchycode/Usage.js', import.meta.url), 'utf8')
const {panel, highest, refreshAfter} = runInNewContext(source + '\n;({panel, highest, refreshAfter})')
const home = mkdtempSync(join(tmpdir(), 'provider-check-'))
const state = join(home, 'state')
const env = {HOME:home, PATH:process.env.PATH, XDG_STATE_HOME:state, PBRAINCODE_HOME:home, OMARCHYCODE_HOME:home}
const invoke = (...args) => execFileSync(app,args,{env, cwd:home, encoding:'utf8', timeout:8000})
const directory = join(state, 'omarchy/agents/usage')
const usage = join(directory, 'codex.json')
const folder = join(home, 'work')
const expiry = '2099-01-01T00:00:00Z'

function read(names, peak) {
  const data = panel(invoke('panel'))
  assert.deepEqual(Array.from(data.profiles, p => p.name), names)
  assert.deepEqual(JSON.parse(invoke('usage')).map(p => p.name), names)
  assert.equal(highest(data.profiles), peak)
  return data
}

function write(changes={}) {
  const active = {id:'personal', active:true, limits:[{label:'Monthly',percent:0.2}]}
  const work = {id:'work', active:false, fetchedAt:Date.now(),
    limits:[{label:'Weekly',percent:0.75,resetsAt:expiry}],
    resetCredits:{available:2}, ...changes}
  writeFileSync(usage,JSON.stringify({limits:active.limits,accounts:[active,work]}))
}

try {
  mkdirSync(directory,{recursive:true})
  mkdirSync(folder)
  writeFileSync(join(home,'providers.json'),JSON.stringify([{name:'Default',command:'codex'}]))
  write()
  assert.deepEqual(JSON.parse(invoke('usage-accounts','Default')),['personal','work'])
  invoke('account','Office','Default',folder,'work')
  invoke('account','Other','Office',folder)
  const all = ['Default','Office','Other']
  const first = read(all,75)
  assert.equal(first.profiles[1].usage,'Weekly 75% used, 25% left')
  assert.equal(first.profiles[1].reset,'Free resets: 2 · Weekly '+expiry)
  assert.equal(first.profiles[2].usage,'Unsupported')
  assert.equal(first.files.filter(path => path === usage).length,1)
  assert.ok(refreshAfter(first.profiles, Date.now()) > 0)
  invoke('disable','Office')
  read(['Default','Other'],20)
  invoke('disable','Default')
  assert.ok(!read(['Other'], null).files.includes(usage))
  invoke('enable','Office')
  for (const [entry,status] of [
    [{offline:true},'Offline'], [{stale:true},'Stale'], [{fetchedAt:1000},'Stale'],
    [{id:'switched'},'Account unavailable'], [{limits:[{percent:1,resetsAt:'2001-01-01T00:00:00Z'}],
      resetCredits:{available:2,nextExpiresAt:'2001-01-01T00:00:00Z'}},'Stale']
  ]) {
    write(entry)
    const office = read(['Office','Other'],null).profiles[0]
    assert.equal(office.usage,status)
    assert.equal(office.reset,'')
  }
  write({limits:[{percent:0}],resetCredits:{available:0}})
  const current = read(['Office','Other'],0).profiles[0]
  assert.equal(current.reset,'Free resets: 0')
  assert.equal(current.usage,'Limit 0% used, 100% left')
  console.log('PASS: scoped account limits, badge, resets, expiry, disable, refresh and zero')
} finally {
  rmSync(home,{recursive:true,force:true})
}
