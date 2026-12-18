// Replay scripted input through the retained 0.6.11 hook. No OS listener,
// microphone or user config. The Rust suite consumes the same traces.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import ts from 'typescript';

const cases = [
  ['tap', ['RightAlt'], [[0,'RightAlt'], [42,'-RightAlt']]],
  ['auto repeat', ['RightCtrl'], [[0,'RightCtrl'],[230,'RightCtrl'],[270,'-RightCtrl']]],
  ['toggle', ['RightCtrl'], [[0,'RightCtrl'],[42,'-RightCtrl'],[540,'RightCtrl'],[560,'-RightCtrl']]],
  ['debounce', ['F2'], [[0,'F2'],[20,'-F2'],[50,'F2'],[60,'-F2'],[151,'F2']]],
  ['tap prefix', ['RightAlt','RightAlt+.'], [[0,'RightAlt'],[35,'-RightAlt']]],
  ['hold prefix', ['RightAlt','RightAlt+.'], [[0,'RightAlt'],[305,'-RightAlt']]],
  ['chord', ['RightAlt','RightAlt+.'], [[0,'RightAlt'],[62,'Period'],[90,'-RightAlt'],[115,'-Period']]],
  ['interrupted prefix', ['RightAlt','RightAlt+.'], [[0,'RightAlt'],[28,'Tab'],[46,'-Tab'],[64,'-RightAlt']]],
  ['left vs right', ['RightCtrl'], [[0,'LeftCtrl'],[10,'-LeftCtrl'],[550,'RightCtrl']]],
  ['choice at stop', ['RightAlt','RightCtrl'], [[0,'RightAlt'],[32,'-RightAlt'],[1220,'RightCtrl']]],
  ['modifier chord', ['LeftShift+RightAlt'], [[0,'LeftShift'],[60,'RightAlt'],[67,'-RightAlt'],[80,'-LeftShift']]],
  ['number', ['LeftCtrl+2'], [[0,'LeftCtrl'],[32,'Digit2'],[37,'-Digit2'],[43,'-LeftCtrl']]],
  ['letter', ['LeftAlt+g'], [[0,'LeftAlt'],[30,'KeyG'],[45,'-KeyG'],[60,'-LeftAlt']]],
  ['empty', [], [[0,'RightCtrl'],[60,'-RightCtrl']]],
];
const source = fs.readFileSync(new URL('../src/hooks/useShortcut.ts', import.meta.url),'utf8');
const code = ts.transpileModule(source, {compilerOptions: {
  target:ts.ScriptTarget.ES2020, module:ts.ModuleKind.CommonJS,
}}).outputText;
async function record([name, bindings, events]) {
  let now = 1000, receive, timer;
  const hits = [], hooks = {}, effects = [];
  const react = {useState:s=>[s,()=>{}],useRef:current=>({current}),useCallback:f=>f,useEffect:f=>effects.push(f)};
  const commands = {isListening:()=>true,clearBlockRule(){},setShortcutBlock(){}};
  const keyhook = {commands,events:{keyEventPayload:{listen(f){receive=f;return ()=>{};}}}};
  const modules = {react,'@tauri-keyhook':keyhook,'../services/log':{createLogger:()=>new Proxy({}, {get:()=>()=>{}})},
    '../utils/keyboard':{formatShortcut:s=>s}};
  const clock={now:()=>now}, win={addEventListener(){},removeEventListener(){},
    setTimeout(f,ms){timer={f,at:now+ms};return 1;}};
  const run = Function('exports','require','Date','performance','window','document','navigator','clearTimeout',code);
  run(hooks,n=>{assert(n in modules,n);return modules[n];},clock,clock,win,win,{userAgent:'test'},()=>{timer=null;});
  const api=hooks.useShortcut({onShortcutTriggered:(scene,skip,at)=>{
    assert.equal(skip,false);
    hits.push([scene,at-1000,now-1000]);
  }});
  effects.forEach(f=>f());
  for(const [index,binding] of bindings.entries()) await api.registerShortcut(binding,String(index));
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(typeof receive,'function');
  function advance(time){
    if(timer && timer.at<=time){now=timer.at;const {f}=timer;timer=null;f();}
    now=time;
  }
  for(const [at,key] of events){
    advance(1000+at);
    receive({payload:{keycode:key.replace(/^-/,'') ,eventType:key.startsWith('-')?'up':'down'}});
  }
  advance(now+200);
  return {name,bindings,events,hits};
}
const traces=await Promise.all(cases.map(record));
const fixture=new URL('./shortcuts-0.6.11.json',import.meta.url);
if(process.argv.includes('--record')) fs.writeFileSync(fixture,'[\n'+traces.map(t=>'  '+JSON.stringify(t)).join(',\n')+'\n]\n');
assert.deepEqual(traces,JSON.parse(fs.readFileSync(fixture,'utf8')));
console.log('Legacy shortcut traces matched:',traces.length);
