import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { join } from 'node:path'
import { runInNewContext } from 'node:vm'

const base = 'parkerrdev.omarchycode'
const folder = join(homedir(),'.config/omarchy/plugins',base)
const app = join(homedir(),'.local/bin/tasto')
for (const file of ['Usage.js','BarWidget.qml','manifest.json','i18n/en.json','LICENSE.omarchy']) {
  const installed = readFileSync(join(folder,file))
  const local = readFileSync(new URL('./'+base+'/'+file,import.meta.url))
  assert.ok(installed.equals(local), 'Installed '+file+' differs from the checkout')
}
const source = readFileSync(join(folder,'Usage.js'),'utf8')
const {panel,highest} = runInNewContext(source+'\n;({panel,highest})')
const enabled = JSON.parse(execFileSync('omarchy',['plugin','list','--json'],{timeout:10000}))
assert.ok(enabled.some(p=>p.id===base && p.enabled),'Enable the installed usage button first')

function snapshot(env) {
  const read = cmd => execFileSync(app,[cmd],{env,encoding:'utf8',timeout:8000})
  const rows = panel(read('panel')).profiles
  const cli = JSON.parse(read('usage'))
  assert.ok(rows && rows.length === cli.length)
  for (const [i,p] of cli.entries()) {
    const displayed = rows[i]
    assert.ok(displayed.name === p.name && displayed.peak === p.peak, 'Profile ordering or badge changed')
    assert.ok(displayed.usage === (p.usage || p.usage_status) && displayed.reset === (p.reset || ''),
      'Meter or credit text differs from the CLI')
  }
  const peaks = cli.map(p=>p.peak).filter(Number.isFinite)
  assert.equal(highest(rows),peaks.length ? Math.max(...peaks) : null)
  return cli
}

function limits(report, modified) {
  const row = report.accounts?.length ? report.accounts.find(a=>a.active) : report
  const now = Date.now()
  const fetched = row?.fetchedAt || row?.limitsFetchedAt || modified
  if (!row || report.offline || row.offline || row.ready===false || report.ready===false ||
      row.stale || row.limitsStale || Math.min(modified,fetched) <= now - 3600000) return []
  return (row.limits || []).filter(l=>Number.isFinite(l.percent) && l.percent>=0 && l.percent<=1 &&
      !(Date.parse(l.resetsAt)<=now))
}

const current = snapshot(process.env)
console.log('Enabled profiles matched the installed bar parser:',current.length)
const root = join(process.env.XDG_STATE_HOME || join(homedir(),'.local/state'),'omarchy/agents/usage')
const files = readdirSync(root).filter(name=>/^[a-zA-Z0-9-]+\.json$/.test(name)).sort()
assert.ok(files.length && files.length<=64)
const workspace = mkdtempSync(join(tmpdir(),'collector-check-'))
try {
  const profiles = files.map(file=>({name:file.slice(0,-5),command:'cat',usage_file:join(root,file)}))
  writeFileSync(join(workspace,'providers.json'),JSON.stringify(profiles))
  const reports = snapshot({HOME:workspace,PBRAINCODE_HOME:workspace,OMARCHYCODE_HOME:workspace})
  let windows=0
  for (const [index,profile] of profiles.entries()) {
    const file = profile.usage_file
    const record = JSON.parse(readFileSync(file,'utf8'))
    const entries = limits(record,statSync(file).mtimeMs)
    const observed = reports[index]
    assert.ok(observed.name===profile.name)
    const values = entries.map(l=>Math.round(100*l.percent))
    assert.ok(observed.peak===(values.length ? Math.max(...values) : null),'Usage differs from collector')
    for (const [i,entry] of entries.entries()) {
      const used=values[i]
      assert.ok(observed.usage?.includes(used+'% used, '+(100-used)+'% left'))
      if (entry.resetsAt) assert.ok(observed.reset?.includes(entry.resetsAt))
      windows++
    }
  }
  assert.ok(windows>0,'No fresh provider limit to verify')
  console.log('Collected records:',profiles.length,'Verified current windows:',windows)
} finally {
  rmSync(workspace,{recursive:true,force:true})
}
