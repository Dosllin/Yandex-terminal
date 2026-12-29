const fs=require('fs'),vm=require('vm'),assert=require('node:assert')
function run(hash='#'+'a'.repeat(22)){const path=require('path').join(__dirname,'../src/phone.html');let expire;
const html=fs.readFileSync(path,'utf8')
function node(){return {style:{setProperty(){}},classList:{toggle(){}},children:[],value:0,removeAttribute(k){delete this[k]},setAttribute(){},click(){this.onclick()},append(...v){this.children.push(...v)},replaceChildren(...v){this.children=v}}}
const els=Object.fromEntries([...html.matchAll(/id="(\w+)"/g)].map(m=>[m[1],node()]))
let sent=[],sock;
const ctx={document:{body:node(),getElementById(id){assert(els[id],id);return els[id]},createElement:node,querySelectorAll:()=>[]},performance,matchMedia:()=>({matches:true}),cancelAnimationFrame(){},requestAnimationFrame(){},setTimeout(f){expire=f},clearTimeout(){expire=null},location:{hash,host:'127.0.0.1'},history:{replaceState(){}},WebSocket:class{constructor(){sock=this;this.readyState=0}close(){this.closed=true}send(s){sent.push(JSON.parse(s))}},TextEncoder,confirm:()=>true}
vm.runInNewContext(html.split('<script>')[1].split('</script>')[0],ctx)
return {els,sent,sock,timeout:()=>expire()}}
let {els:b,sent,sock}=run()
assert(b.notice.textContent.includes('Подключаюсь'))
sock.readyState=1
sock.onopen()
assert(b.notice.textContent.includes('Enter'))
let fail=run()
fail.timeout()
assert(fail.sock.closed)
assert(fail.els.notice.textContent.includes('Wi-Fi'))
assert(run('').els.notice.textContent.includes('кода'))
const snap={name:'Тест',artist:'Артист',playing:true,at:0,volume:50,queue:[[0,'A','B']],found:[[0,'test','hit']],version:2,pos:23456,duration:180000,rating:'♥',count:1,start:0,rev:1,canSeek:true,yandex:true,tint:[80,160,40],catalog:{title:'',found:[],notice:'',version:0,offset:0}}
function message(x){sock.onmessage({data:JSON.stringify(x)})}
message(snap);message({art:'data:image/jpeg;base64,xxx'});assert.equal(b.art.hidden,false)
message({art:''});assert.equal(b.art.hidden,true)
for(const id of ['next','prev','play','like','dislike','mute','wave','show','findTab'])b[id].click()
b.query.value='Кино';b.form.onsubmit({preventDefault(){}})
snap.catalog={version:1,title:'Поиск',notice:'',offset:0,found:[[0,'title','artist',false]]};message(snap)
b.found.children[0].children[1].click();b.queueTab.click();b.list.children[0].children[0].click();b.libTab.click();b.playlists.click()
snap.catalog={version:2,title:'Плейлисты',notice:'',offset:0,found:[[3,'my list','Nikita',true]]};message(snap)
b.found.children[0].children[0].click()
snap.catalog={version:3,title:'my list',notice:'',offset:0,found:[[4,'New','Artist',false]],next:true};message(snap)
b.catNext.click();b.found.children[0].children[2].click();b.found.children[0].children[0].click();
b.seek.value=8100;b.seek.oninput();b.seek.onchange()
assert.equal(sent.at(-1).ms,8100)
b.off.click()
assert.equal(sent.map(m=>m.op).join(' '),'next prev toggle like dislike volume wave visual search add play library browse results add listen seek disconnect')
console.log('Phone smoke OK')
