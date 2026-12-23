// JavaScript (feature `script`). Chrome runs the same inline scripts; Sumi runs them with { scripts: true }.
// Scripts sit after the elements they touch (Sumi runs all scripts after parsing, Chrome while parsing).
const o = { scripts: true };
const S = (name, html, css = '', extra = {}) => ({ name: 'script-' + name, width: 400, height: 220, html, css, opts: o, ...extra });

export default [
  S('bar-chart', `<div id="chart"></div><script>
const data=[40,75,20,95,60,30,85];
const c=document.getElementById('chart');
data.forEach((v,i)=>{const b=document.createElement('div');b.className='bar';b.style.height=v+'%';b.style.background='hsl('+(i*40)+',70%,50%)';c.appendChild(b);});
</script>`, '#chart{display:flex;align-items:flex-end;gap:8px;height:200px;padding:10px;box-sizing:border-box;background:#f4f4f8}.bar{width:40px}'),

  S('table-json', `<script type="application/json" id="rows">[{"n":"Ada","s":92},{"n":"Linus","s":78},{"n":"Grace","s":85}]</script>
<div id="t"></div><script>
const rows=JSON.parse(document.getElementById('rows').textContent);
const t=document.getElementById('t');
for(const r of rows){const d=document.createElement('div');d.className='r';d.innerHTML='<span>'+r.n+'</span><b>'+r.s+'</b>';t.append(d);}
</script>`, '#t{display:flex;flex-direction:column;width:300px;margin:12px}.r{display:flex;justify-content:space-between;padding:8px 12px;border-bottom:1px solid #ccc;background:#fff}.r b{color:#0a7}'),

  S('calendar', `<div id="cal"></div><script>
const first=new Date(2026,0,1), days=new Date(2026,1,0).getDate(), pad=first.getDay();
const cal=document.getElementById('cal');
for(let i=0;i<pad;i++){cal.appendChild(document.createElement('i'));}
for(let d=1;d<=days;d++){const c=document.createElement('span');c.textContent=d;if((pad+d-1)%7===0||(pad+d-1)%7===6)c.className='we';cal.appendChild(c);}
</script>`, '#cal{display:grid;grid-template-columns:repeat(7,40px);gap:4px;padding:10px}#cal span{display:block;height:32px;line-height:32px;text-align:center;background:#eef;border-radius:4px}#cal .we{background:#fdd}#cal i{display:block}', { height: 260 }),

  S('theme-toggle', `<div id="app" class="card"><p>Theme</p></div><script>
const a=document.getElementById('app');
a.classList.add('dark');a.classList.toggle('big');a.classList.toggle('big');a.classList.add('x','y');a.classList.remove('x');a.classList.replace('y','z');
if(a.classList.contains('z'))a.classList.add('ok');
</script>`, '.card{display:block;padding:20px;margin:10px;background:#fff;border:2px solid #333}.card.dark{background:#223;color:#fff}.card.ok p{color:#fa0;font-size:28px}.big{padding:80px}'),

  S('innerhtml-list', `<ul id="l" style="display:block;margin:0;padding:10px 30px"></ul><script>
const items=['Alpha','Beta','Gamma'];
document.getElementById('l').innerHTML=items.map((x,i)=>\`<li style="color:hsl(\${i*100},60%,40%)">\${i+1}. \${x}</li>\`).join('');
</script>`, 'li{display:block;font-size:22px;padding:4px}'),

  S('svg-line-chart', `<div id="host" style="display:block"></div><script>
const NS='http://www.w3.org/2000/svg';
const pts=[10,40,25,70,55,90,60];
const svg=document.createElementNS(NS,'svg');
svg.setAttribute('width','300');svg.setAttribute('height','150');svg.setAttribute('viewBox','0 0 300 150');
const line=document.createElementNS(NS,'polyline');
line.setAttribute('points',pts.map((v,i)=>(i*50)+','+(140-v)).join(' '));
line.setAttribute('fill','none');line.setAttribute('stroke','#e33');line.setAttribute('stroke-width','3');
svg.appendChild(line);
pts.forEach((v,i)=>{const c=document.createElementNS(NS,'circle');c.setAttribute('cx',i*50);c.setAttribute('cy',140-v);c.setAttribute('r',5);c.setAttribute('fill','#36c');svg.appendChild(c);});
document.getElementById('host').appendChild(svg);
</script>`, '#host{padding:20px;background:#fafafa}'),

  S('timer-order', `<pre id="o" style="display:block;font-size:18px;margin:12px"></pre><script>
const o=document.getElementById('o');const log=(s)=>{o.textContent+=s+'\\n'};
setTimeout(()=>log('timeout 40'),40);
setTimeout(()=>log('timeout 0'),0);
Promise.resolve().then(()=>log('promise'));
queueMicrotask(()=>log('microtask'));
let n=0;const iv=setInterval(()=>{log('tick '+(++n));if(n===3)clearInterval(iv);},4);
log('sync');
</script>`),

  S('error-then-ok', `<div id="a" style="display:block;padding:20px;font-size:24px">before</div>
<script>undefinedFunction();document.getElementById('a').textContent='never';</script>
<script>document.getElementById('a').style.background='#cfc';document.getElementById('a').textContent='second script ran';</script>`),

  S('style-api', `<div id="b" style="display:block;width:100px"></div><script>
const b=document.getElementById('b');
b.style.height='60px';b.style.backgroundColor='tomato';b.style.setProperty('border-radius','12px');
b.style.marginLeft='40px';b.style.marginTop='20px';b.style.removeProperty('width');b.style.width='200px';
if(b.style.getPropertyValue('height')==='60px')b.style.color='red';
</script>`),

  S('dataset', `<div id="m" data-label="Revenue" data-value-pct="70" style="display:block;margin:16px;font-size:20px"></div><script>
const m=document.getElementById('m');
m.textContent=m.dataset.label+': '+m.dataset.valuePct+'%';
const bar=document.createElement('div');bar.style.height='14px';bar.style.background='#39f';bar.style.width=m.dataset.valuePct*2+'px';m.appendChild(bar);
m.dataset.done='yes';m.style.borderLeft=m.dataset.done==='yes'?'6px solid green':'none';
</script>`),

  S('clone-template', `<div id="tpl" style="display:none"><div class="chip"><b>Tag</b></div></div><div id="out"></div><script>
const t=document.querySelector('#tpl .chip'),out=document.getElementById('out');
['red','green','blue','orange'].forEach(c=>{const k=t.cloneNode(true);k.style.background=c;k.firstChild.textContent=c;out.appendChild(k);});
</script>`, '#out{display:flex;flex-wrap:wrap;gap:8px;padding:12px}.chip{display:block;padding:6px 14px;color:#fff;border-radius:99px}'),

  S('insert-adjacent', `<div id="box" style="display:block;padding:10px;background:#eee"><p id="mid" style="display:block;margin:4px;background:#ffd">mid</p></div><script>
const mid=document.getElementById('mid');
mid.insertAdjacentHTML('beforebegin','<p style="display:block;margin:4px;background:#cdf">first</p>');
mid.insertAdjacentHTML('afterend','<p style="display:block;margin:4px;background:#dfc">last</p>');
const p=document.createElement('p');p.style.cssText='display:block;margin:4px;background:#fcd';p.textContent='prepended';
document.getElementById('box').prepend(p);
mid.after('after-text');
</script>`),

  S('query-all', `<div class="g"><i class="c">1</i><i class="c">2</i><i class="c hot">3</i><i class="c">4</i></div><script>
document.querySelectorAll('.g .c').forEach((e,i)=>{e.style.width=(20+i*15)+'px';});
document.querySelector('.c.hot').style.background='#f66';
document.querySelectorAll('i:nth-child(odd)').forEach(e=>e.style.opacity='0.5');
</script>`, '.g{display:flex;flex-direction:column;gap:6px;padding:12px}.c{display:block;height:24px;background:#69f;font-style:normal;color:#fff}'),

  S('closest-matches', `<section class="s"><div class="in"><span id="sp">x</span></div></section><script>
const sp=document.getElementById('sp');
const s=sp.closest('.s');
s.style.background=sp.matches('div > span')?'#cfc':'#fcc';
sp.closest('.in').style.padding=(sp.parentElement===sp.closest('.in'))?'30px':'5px';
if(s.contains(sp)&&!sp.contains(s))sp.style.color='blue';
</script>`, '.s{display:block;margin:10px}.in{display:block}', {}),

  S('replace-remove', `<div id="r" style="display:block;padding:10px"><p id="a" style="display:block;background:#fcc">A</p><p id="b" style="display:block;background:#cfc">B</p><p id="c" style="display:block;background:#ccf">C</p></div><script>
const r=document.getElementById('r');
document.getElementById('a').remove();
const n=document.createElement('p');n.textContent='B replaced';n.style.cssText='display:block;background:#ff9';
document.getElementById('b').replaceWith(n);
r.appendChild(document.getElementById('c'));
r.insertBefore(document.createTextNode('text node'),n);
</script>`),

  S('textcontent-escape', `<div id="t" style="display:block;padding:14px;font-size:20px"></div><script>
const t=document.getElementById('t');
t.textContent='<b>not bold</b> & friends';
const d=document.createElement('div');d.innerHTML='<b>bold</b> <i>italic</i>';t.appendChild(d);
t.appendChild(document.createElement('hr'));
</script>`),

  S('fragment', `<div id="h" style="display:flex;flex-direction:column;padding:12px"></div><script>
const f=document.createDocumentFragment();
for(let i=1;i<=5;i++){const r=document.createElement('div');r.textContent='Row '+i;r.style.padding='4px';r.style.background=i%2?'#eef':'#fff';f.appendChild(r);}
document.getElementById('h').appendChild(f);
</script>`),

  S('dom-content-loaded', `<p id="p" style="display:block;font-size:22px;margin:16px">waiting</p><script>
const p=document.getElementById('p');
p.textContent='state:'+document.readyState;
document.addEventListener('DOMContentLoaded',()=>{p.textContent+=' > dcl:'+document.readyState;});
window.addEventListener('load',()=>{p.textContent+=' > load:'+document.readyState;p.style.color='green';});
</script>`),

  S('progress-bars', `<div id="p"></div><script>
const d={Design:80,Build:55,Test:30,Ship:10};
const p=document.getElementById('p');
for(const k in d){const row=document.createElement('div');row.className='row';const l=document.createElement('span');l.textContent=k;const tr=document.createElement('div');tr.className='tr';const f=document.createElement('div');f.className='f';f.style.width=d[k]+'%';tr.appendChild(f);row.append(l,tr);p.appendChild(row);}
</script>`, '#p{display:block;padding:14px}.row{display:flex;align-items:center;gap:10px;margin-bottom:10px}.row span{width:60px;font-size:14px}.tr{display:block;width:240px;height:14px;background:#ddd;border-radius:7px;overflow:hidden}.f{display:block;height:14px;background:#07c}'),

  S('donut-svg', `<div id="h" style="display:block;padding:20px"></div><script>
const NS='http://www.w3.org/2000/svg';const svg=document.createElementNS(NS,'svg');
svg.setAttribute('width',160);svg.setAttribute('height',160);svg.setAttribute('viewBox','0 0 160 160');
const parts=[['#e55',30],['#5a5',45],['#58f',25]];let a=-90;
for(const [c,v] of parts){const ang=v*3.6;const r=60;const x1=80+r*Math.cos(a*Math.PI/180),y1=80+r*Math.sin(a*Math.PI/180);const x2=80+r*Math.cos((a+ang)*Math.PI/180),y2=80+r*Math.sin((a+ang)*Math.PI/180);
const p=document.createElementNS(NS,'path');p.setAttribute('d','M80 80 L'+x1.toFixed(2)+' '+y1.toFixed(2)+' A60 60 0 '+(ang>180?1:0)+' 1 '+x2.toFixed(2)+' '+y2.toFixed(2)+' Z');p.setAttribute('fill',c);svg.appendChild(p);a+=ang;}
document.getElementById('h').appendChild(svg);
</script>`),

  S('number-format', `<div id="n" style="display:block;font-size:20px;padding:16px;line-height:1.5"></div><script>
const n=document.getElementById('n');
const vals=[1234567.891,42,0.5];
n.innerHTML=vals.map(v=>'<div>'+v.toLocaleString('en-US')+'</div>').join('')+'<div>'+(1234.5).toFixed(2)+'</div><div>'+(12.5).toLocaleString('en-US',{minimumFractionDigits:2})+'</div>';
</script>`),

  S('heatmap', `<div id="hm"></div><script>
const hm=document.getElementById('hm');
for(let y=0;y<6;y++)for(let x=0;x<12;x++){const c=document.createElement('div');const v=Math.abs(Math.sin(x*0.7+y))*100;c.style.background='hsl(210,80%,'+(95-v*0.6)+'%)';hm.appendChild(c);}
</script>`, '#hm{display:grid;grid-template-columns:repeat(12,26px);gap:3px;padding:14px}#hm div{height:26px;border-radius:3px}'),

  S('module-script', `<div id="m" style="display:block;padding:20px;font-size:26px">?</div><script type="module">
const msg=['mod','ule'].join('');
document.getElementById('m').textContent='ran '+msg;
</script><script src="https://example.invalid/x.js"></script><script type="text/plain">document.getElementById('m').textContent='WRONG'</script>`),

  S('window-size', `<div id="w" style="display:block;padding:20px;font-size:22px"></div><script>
document.getElementById('w').textContent=innerWidth+'x'+innerHeight+' @'+devicePixelRatio+' '+(window===globalThis)+' '+(self===window)+' '+document.body.tagName;
</script>`),

  S('storage-misc', `<div id="m" style="display:block;padding:16px;font-size:18px;line-height:1.6"></div><script>
localStorage.setItem('k','v1');
const q=new URLSearchParams('a=1&b=two&a=3');
const sc=structuredClone({x:[1,2,{y:3}]});
document.getElementById('m').innerHTML=[localStorage.getItem('k'),localStorage.getItem('zz'),q.get('b'),q.getAll('a').join('+'),JSON.stringify(sc)].join('<br>');
</script>`),

  S('hidden-attr', `<div id="a" style="display:block;padding:10px;background:#fcc">visible</div><div id="b" style="display:block;padding:10px;background:#ccf">toggled off</div><script>
document.getElementById('b').style.display='none';
document.getElementById('a').hidden=false;
const c=document.createElement('div');c.style.cssText='display:block;padding:10px;background:#cfc';c.textContent='created';document.body.appendChild(c);
</script>`),

  S('dom-walk', `<div id="root" style="display:block;padding:10px;font-size:18px"><b>one</b><i>two</i><u>three</u></div><script>
const r=document.getElementById('root');const parts=[];
let n=r.firstElementChild;while(n){parts.push(n.tagName+':'+n.textContent);n=n.nextElementSibling;}
parts.push('n='+r.children.length+' last='+r.lastChild.nodeName+' parent='+r.parentNode.nodeName.toLowerCase());
const s=document.createElement('div');s.style.display='block';s.style.marginTop='8px';s.textContent=parts.join(' | ');r.appendChild(s);
</script>`, '', { width: 460 }),
];
