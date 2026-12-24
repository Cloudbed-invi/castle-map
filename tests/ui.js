(async()=>{
const R=[];const ok=(n,c,x)=>R.push((c?'ok   ':'FAIL ')+n+(c?'':' :: '+JSON.stringify(x)));
const $=s=>document.querySelector(s),$$=s=>[...document.querySelectorAll(s)],W=ms=>new Promise(r=>setTimeout(r,ms));
const st=()=>JSON.parse(localStorage.sunfireMapState);const map=$('#map');
const at=(x,y)=>{const m=$('#world').getScreenCTM();return[x*m.a+m.e,y*m.d+m.f]};
const c=n=>{const b=$(`[data-n="${n}"]`).getBoundingClientRect();return[b.x+b.width/2,b.y+b.height/2]};
const ev=(t,[x,y],o={})=>{const el=o.on||document.elementFromPoint(x,y)||map;el.dispatchEvent(new PointerEvent(t,{bubbles:true,cancelable:true,clientX:x,clientY:y,pointerId:1,isPrimary:true,button:0,buttons:1,...o}))};
const drag=(a,b,o={})=>{ev('pointerdown',a,o);ev('pointermove',b,{...o,on:map});ev('pointerup',b,{...o,on:map})};
const key=(k,o={},t=document.body)=>t.dispatchEvent(new KeyboardEvent('keydown',{key:k,bubbles:true,cancelable:true,...o}));
const type=(el,v)=>{el.value=v;el.dispatchEvent(new Event('input',{bubbles:true}));el.dispatchEvent(new Event('change',{bubbles:true}))};
const fill=n=>$(`[data-n="${n}"]`).getAttribute('fill');
$('[data-map=SvS]').click();$('#reset-map').click();$('#fit').click();$('[data-tool=paint]').click();
drag(c(109),c(121));ok('fast drag paints whole edge 109-121',Object.keys(st().cellColors).length===13,st().cellColors);
key('z',{ctrlKey:true});ok('undo is one step',Object.keys(st().cellColors).length===0);
key('y',{ctrlKey:true});ok('redo',Object.keys(st().cellColors).length===13);
drag(c(109),c(109));ok('same colour toggles off',fill(109)==='#ffffff');
$$('#swatches button')[5].click();drag(c(1),c(1));ok('black cell: red border',getComputedStyle($('[data-n="1"]')).stroke==='rgb(239, 68, 68)',getComputedStyle($('[data-n="1"]')).stroke);
$('[data-tool=erase]').click();drag(c(110),c(121));ok('eraser clears any colour',Object.keys(st().cellColors).join()==='1',st().cellColors);
// pinch must not paint
$('[data-tool=paint]').click();const before=JSON.stringify(st().cellColors);
ev('pointerdown',c(20),{pointerId:5,pointerType:'touch'});ev('pointerdown',c(8),{pointerId:6,isPrimary:false,on:map});
const p8=c(8);ev('pointermove',[p8[0]+80,p8[1]],{pointerId:6,isPrimary:false,on:map});
ok('pinch zooms',parseInt($('#zoom').textContent)>100,$('#zoom').textContent);
ev('pointerup',c(8),{pointerId:6,isPrimary:false,on:map});ev('pointerup',c(20),{pointerId:5,on:map});
ok('pinch leaves no paint',JSON.stringify(st().cellColors)===before&&fill(20)==='#ffffff');
$('#fit').click();
// wheel anchor
const a0=c(60);map.dispatchEvent(new WheelEvent('wheel',{deltaY:-100,clientX:a0[0],clientY:a0[1],bubbles:true,cancelable:true}));const a1=c(60);
ok('wheel zoom anchored at pointer',Math.hypot(a1[0]-a0[0],a1[1]-a0[1])<1,[a0,a1]);
drag(c(60),[a1[0]+40,a1[1]+10],{button:2,buttons:2});const a2=c(60);ok('right-drag pans, no paint',Math.abs(a2[0]-a1[0]-40)<1&&fill(60)==='#ffffff',[a1,a2]);
for(let i=0;i<2;i++)map.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}));ok('double right-click fits',$('#zoom').textContent==='100%');
// labels
const n0=st().floatingTexts.length;$('[data-open=details]').click();$('#add-label').click();
ok('add label',st().floatingTexts.length===n0+1&&document.body.dataset.tool==='edit');
const lt=()=>$('[data-label-text]');type(lt(),'Équipe 🔥 <b>x</b>');ok('label text is literal',$('#labels text').textContent==='Équipe 🔥 <b>x</b>'&&!$('#labels b'));
const L=()=>{const b=$('#labels rect').getBoundingClientRect();return[b.x+b.width/2,b.y+b.height/2]};
$('#close').click();const l0=L();drag([l0[0]+10,l0[1]],[l0[0]-50,l0[1]+30]);const l1=L();ok('label drags without jumping',Math.abs(l1[0]-l0[0]+60)<2&&Math.abs(l1[1]-l0[1]-30)<2,[l0,l1]);
type($('[data-label-size]'),'80');type($('[data-label-rotate]'),'45');ok('size and angle',st().floatingTexts[0].size===80&&st().floatingTexts[0].rotate===45);
key('Backspace',{},lt());ok('backspace while typing keeps label',st().floatingTexts.length===1);
document.activeElement.blur();key('Delete');ok('delete removes selected',st().floatingTexts.length===0);
$('#undo').click();ok('label delete undoes',st().floatingTexts.length===1&&$('[data-label-text]'));
for(let i=0;i<3;i++)$('#add-label').click();ok('align offered at 4',!$('#align').hidden);$('#align').click();ok('align',new Set(st().floatingTexts.map(t=>t.x+','+t.y)).size===4);
// nothing being edited may sit behind the panel
const box=e=>e.getBoundingClientRect(),clear=e=>{const b=box(e),x=b.x+b.width/2,y=b.y+b.height/2,s=box($('#stage')),p=box($('#panel')),over=x>p.left&&x<p.right&&y>p.top&&y<p.bottom;return x>s.left&&x<s.right&&y>s.top&&y<s.bottom&&!over};
// borders
$('#close').click();ok('close hides panel',$('#panel').hidden);$('#fit').click();
const H=s=>{const b=$(s).getBoundingClientRect();return[b.x+b.width/2,b.y+b.height/2]};
const ln=JSON.stringify(st().lines);const e=H('#handles circle[data-line="0"][data-end="end"]');drag(e,[-500,-500]);ok('border end drags, clamped to map',JSON.stringify(st().lines)!==ln&&st().lines.n.every(p=>p.u>=-.5&&p.v>=-.5&&p.u<=13.5&&p.v<=13.5),st().lines.n);
$('#undo').click();ok('border drag undoes',JSON.stringify(st().lines)===ln);
const s=H('#handles line[data-line="0"][data-seg="3"]');drag(s,[s[0]+60,s[1]+30]);ok('segment slides',JSON.stringify(st().lines)!==ln);
$('#reset-lines').click();ok('reset borders',JSON.stringify(st().lines)===ln);
// palette
$('[data-open=details]').click();const act=()=>$('#swatches [aria-pressed=true]').dataset.color;
type($('#add-color'),'#22d3ee');ok('custom colour added and active',act()==='#22d3ee'&&st().paletteColors.at(-1)==='#22d3ee');
$('[data-remove="#22d3ee"]').click();ok('removing active colour moves on',st().paletteColors.includes(st().activeColor)&&act()===st().activeColor,st().activeColor);
type($('[data-legend="#000000"]'),'Team A');ok('legend saved',st().legendMap['#000000']==='Team A');
type($('#title'),'A very long castle title that would overflow');await W(50);const tb=$('#titles text').getBBox(),rb=$('#titles rect').getBBox();ok('long title fits its box',tb.width<=rb.width,[tb.width,rb.width]);
type($('#title'),'');type($('#our-state'),'');type($('#enemy-state'),'');type($('#subtitle'),'');ok('empty titles hide box',!$('#titles').children.length);type($('#title'),'SunFire Castle');type($('#subtitle'),'State vs State');
key('b',{},$('#title'));key('h',{},$('#title'));ok('shortcuts ignored while typing',document.body.dataset.tool!=='pan');
key('Escape');ok('escape closes',$('#panel').hidden);
$('[data-open=help]').click();ok('help opens once',$$('section[data-panel]:not([hidden])').length===1);$('#close').click();
// share round trip
const mine=JSON.stringify(st());let copied='';navigator.clipboard.writeText=async t=>{copied=t};
$('[data-open=share]').click();$('#for-public').click();$('#copy-link').click();await W(80);ok('public SvS asks for state numbers',copied===''&&document.activeElement.id==='our-state',copied.slice(0,60));
$('[data-open=share]').click();$('#for-members').click();$('#copy-link').click();await W(80);ok('link copied',copied.startsWith(location.origin+location.pathname+'#'),copied.slice(0,80));
const link=copied;navigator.clipboard.writeText=()=>Promise.reject('no');$('#copy-link').click();await W(80);ok('blocked clipboard shows link',$('#result input').value===link&&!$('#result').hidden);
$('#reset-map').click();$('[data-tool=paint]').click();drag(c(77),c(77));const own=JSON.stringify(st());
location.hash=link.split('#')[1];await W(150);ok('pasted link opens',JSON.stringify(st())===mine);ok('hash removed',location.hash==='');
ok('offers my map back',!$('#toast button').hidden);$('#toast button').click();ok('my map restored',JSON.stringify(st())===own);
location.hash='garbage!!';await W(100);ok('bad link leaves map alone',JSON.stringify(st())===own&&/damaged/.test($('#toast').textContent));
// names
$('#reset-map').click();$('#fit').click();$('#close').click();$('[data-tool=name]').click();
drag(c(12),c(12));ok('name tool opens card',!$('#cell-card').hidden&&$('#cell-title').textContent==='Cell 12'&&document.activeElement.id==='cell-name',document.activeElement.id);
type($('#cell-name'),'Frosty');ok('name saved',st().names['12']==='Frosty');ok('name shown on cell',$$('#cells text').some(t=>t.textContent==='Frosty'));
ok('name tool never paints',fill(12)==='#ffffff');
$('#close').click();$('[data-tool=paint]').click();$('[data-open=players]').click();$('#fit').click();drag(c(160),c(160));
ok('players open: click opens the cell',$('#cell-title').textContent==='Cell 160'&&document.activeElement.id==='cell-name'&&clear($('[data-n="160"]'))&&fill(160)==='#ffffff',$('#cell-title').textContent);
ok('march time without and with pet',/^\d+s$/.test($('#march-plain').textContent)&&parseInt($('#march-pet').textContent)<parseInt($('#march-plain').textContent),[$('#march-plain').textContent,$('#march-pet').textContent]);
$('#close').click();ok('closing players returns to paint',document.body.dataset.tool==='paint',document.body.dataset.tool);$('[data-open=players]').click();
$('#names-text').value='20 Ice Queen\n134, Frost Bite\nnonsense\n999 X';$('#apply-names').click();
ok('list pasted, bad lines kept',Object.keys(st().names).length===3&&$('#names-text').value==='nonsense\n999 X',$('#names-text').value);
type($('#find'),'fro');const rs=$$('#results button').map(b=>b.textContent);ok('search',rs.length===2&&/^Frosty/.test(rs[0]),rs);
$$('#results button')[1].click();const m134=c(134),sr=$('#stage').getBoundingClientRect(),pr=$('#panel').getBoundingClientRect(),lim=pr.top>sr.top+5?pr.top:sr.bottom;
ok('result brings cell into view',m134[0]>sr.left&&m134[0]<sr.right&&m134[1]>sr.top&&m134[1]<lim,[m134,lim]);
ok('coords shown',$('#cell-coords').textContent==='X:586 Y:586',$('#cell-coords').textContent);
navigator.clipboard.writeText=async t=>{copied=t};$('#copy-coords').click();await W(60);ok('coords copied',copied==='X:586 Y:586',copied);
type($('#find'),'586:586');ok('search by coords',$$('#results button').length===1);type($('#find'),'');
// dates
$('[data-open=details]').click();const ds=[...$('#date').options].filter(o=>o.value);
ok('only castle Saturdays',ds.length>=9&&ds.every(o=>new Date(o.value).getUTCDay()===6&&/(SvS|Internal) battle/.test(o.textContent)),ds.map(o=>o.textContent));
ok('battles alternate',ds.every((o,i)=>!i||(/SvS/.test(o.textContent)!==/SvS/.test(ds[i-1].textContent))));
const nx=ds.filter(o=>/SvS/.test(o.textContent))[1],pick=nx.value,pickText=nx.textContent;$('#date').value=pick;$('#date').dispatchEvent(new Event('change',{bubbles:true}));ok('date chosen',st().exportDate===pick&&$('#battle').textContent===pickText);
// public and members links
type($('#our-state'),'12a3');type($('#enemy-state'),'456');ok('states in subtitle',st().ourState==='123'&&$('#titles').textContent.includes('State 123 vs State 456'),$('#titles').textContent);
$('#close').click();$('#fit').click();$$('#swatches button')[2].click();drag(c(1),c(1));$('[data-color="#60a5fa"]').click();drag(c(2),c(2));$('[data-open=details]').click();type($('[data-legend="#fb923c"]'),'SecretAlliance');$('#add-label').click();
const sideOf=$('[data-side="#fb923c"]');ok('new colours count as us',sideOf.value==='us');
$('[data-open=share]').click();$('#for-public').click();await W(700);ok('preview shown',!$('#preview').hidden&&$('#preview').naturalWidth>300);ok('public leaves names out',/3 .*left out/.test($('#audience-note').textContent),$('#audience-note').textContent);
$('#copy-link').click();await W(80);const pub=copied;$('#for-members').click();ok('members note',/3 .*included/.test($('#audience-note').textContent),$('#audience-note').textContent);
$('#copy-link').click();await W(80);const mem=copied;ok('links differ',pub!==mem);
$('#for-public').click();$('#reset-map').click();$('#close').click();
location.hash=pub.split('#')[1];await W(150);ok('enemy sees two states, one colour each',new Set(Object.values(st().cellColors)).size===2&&JSON.stringify(st().legendMap)==='{"#60a5fa":"State 456","#f472b6":"State 123"}'&&!st().floatingTexts.length&&!JSON.stringify(st()).includes('Secret'),st());ok('public link has no names',!('names' in st())&&$$('#results button').length===0,st().names);
location.hash=mem.split('#')[1];await W(150);ok('members link opens on search',Object.keys(st().names).length===3&&!$('#panel').hidden&&document.activeElement.id==='find'&&document.body.dataset.tool==='pan',document.activeElement.id);
$('#clear-names').click();ok('clear names',!('names' in st()));$('#undo').click();ok('clear names undoes',Object.keys(st().names||{}).length===3);
// automatic
$('#close').click();$('[data-map=SvS]').click();$('#reset-map').click();$('#clear-names').click();type($('#our-state'),'123');type($('#enemy-state'),'456');type($('[data-fill="0"]'),'#fb923c');type($('[data-fill="1"]'),'#60a5fa');
ok('side filled up to the borders',Object.values(st().cellColors).filter(x=>x==='#fb923c').length===40,Object.keys(st().cellColors).length);
type($('[data-legend="#fb923c"]'),'SecretAlliance');const au=()=>$$('#auto text').map(t=>t.textContent);ok('labels write themselves',au().join()==='SecretAlliance,State 456',au());
$('#names-text').value='Ann\nBob';$('#apply-names').click();const nm=st().names||{};ok('names placed on our cells',Object.values(nm).sort().join()==='Ann,Bob'&&Object.keys(nm).every(n=>st().cellColors[n]==='#fb923c')&&$('#names-text').value==='',nm);
$('#auto-labels').click();ok('auto labels switch off',!au().length&&st().autoLabels===false);$('#auto-labels').click();
$('[data-open=share]').click();$('#for-public').click();$('#copy-link').click();await W(80);location.hash=copied.split('#')[1];await W(150);ok('enemy labels show states only',au().join()==='State 123,State 456'&&!JSON.stringify(st()).includes('Secret'),au());
// two maps
$('#close').click();const svs=JSON.stringify(st());$('[data-map=Internal]').click();$('#reset-map').click();ok('internal is its own map',/Internal/.test($('#battle').textContent)&&!Object.keys(st().cellColors).length&&!st().names,st());
ok('no vs on internal',!/ vs /.test($('#titles').textContent),$('#titles').textContent);$('[data-open=details]').click();ok('internal hides states and sides',!$('#our-state').offsetParent&&!$('[data-side]'));
$('#copy-design').click();ok('design copied without names',Object.keys(st().cellColors).length===80&&!st().names);const inn=JSON.stringify(st());
const sd=[...$('#date').options].find(o=>o.value===JSON.parse(svs).exportDate);type($('#date'),sd.value);ok('date opens the SvS map unchanged',JSON.stringify(st())===svs);
$('[data-map=Internal]').click();ok('internal kept',JSON.stringify(st())===inn);
$('[data-open=share]').click();$('#for-members').click();$('#copy-link').click();await W(80);const il=copied;$('#close').click();$('[data-map=SvS]').click();const keep=JSON.stringify(st());location.hash=il.split('#')[1];await W(150);ok('internal link leaves SvS alone',/Internal/.test($('#battle').textContent)&&JSON.stringify(JSON.parse(localStorage.sunfireMapOther))===keep);
$('[data-map=SvS]').click();$('#for-public').click();
// every control stays on screen, and nothing covers the top of the map
$('#close').click();$('#fit').click();const cr=box($('#corner')),t160=c(160);ok('corner is clear of the top cell',!(t160[0]>cr.left&&t160[0]<cr.right&&t160[1]>cr.top&&t160[1]<cr.bottom),[cr.bottom,t160]);
$('#close').click();$('#fit').click();$('[data-tool=name]').click();drag(c(134),c(134));ok('named cell stays visible',clear($('[data-n="134"]')));
$('#fit').click();$('[data-open=details]').click();$('#add-label').click();ok('new label stays visible',clear($('#labels g:last-child rect')));$('#undo').click();$('#close').click();$('#fit').click();
const lost=$$('.tools button,.tabs button,#which button,.add-color').filter(e=>e.offsetParent).filter(e=>{const b=box(e);return b.left<-1||b.top<-1||b.right>innerWidth+1||b.bottom>innerHeight+1||(e.tagName==='BUTTON'&&!e.contains(document.elementFromPoint(b.x+b.width/2,b.y+b.height/2)))});ok('all controls reachable',!lost.length,lost.map(e=>e.title||e.textContent));
return R.filter(x=>x.startsWith('FAIL')).concat(R.filter(x=>x.startsWith('ok')).length+' passed');
})()
