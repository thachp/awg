'use strict';
const byId = id => document.getElementById(id);
const text = (tag, value, cls) => { const e = document.createElement(tag); e.textContent = value; if (cls) e.className = cls; return e; };
function row(container,title,detail,status) {
  const div=text('div','','row'), left=text('div','');
  left.append(text('strong',title),text('small',detail)); div.append(left,text('span',status,'status')); container.append(div);
}
function chart(id,values,max) {
  const box=byId(id);
  box.replaceChildren();
  values.forEach(v=>{const el=text('span','','bar');el.style.setProperty('--height',String(Math.max(4,Math.min(100, v/max*100)))+'%');el.title=String(v);box.append(el)});
}
async function init() {
  const res=await fetch('/api/demo/records');
  if(!res.ok)throw Error('Demo records unavailable');
  const bundle=await res.json(), all=bundle.entry.map(e=>e.resource);
  const conditions=all.filter(r=>r.resourceType==='Condition');
  const observations=all.filter(r=>r.resourceType==='Observation').sort((a,b)=>a.effectiveDateTime.localeCompare(b.effectiveDateTime));
  const pain=observations.filter(r=>r.valueQuantity), bp=observations.filter(r=>r.component);
  byId('pain-value').textContent=pain.at(-1).valueQuantity.value+' / 10';
  byId('bp-value').textContent=bp.at(-1).component.map(c=>c.valueQuantity.value).join('/');
  byId('count').textContent=conditions.length;
  chart('pain-chart',pain.map(r=>r.valueQuantity.value),10);
  chart('bp-chart',bp.map(r=>r.component[0].valueQuantity.value),160);
  conditions.forEach(r=>row(byId('condition-list'),r.code.text,'Fictional sample condition',r.verificationStatus.coding[0].code));
  function render(){
    const view=byId('view').value; byId('pain-card').hidden=view==='bp';byId('bp-card').hidden=view==='pain';const list=byId('event-list');list.replaceChildren();
    observations.slice().reverse().filter(r=>view==='all'||(view==='pain'&&r.valueQuantity)||(view==='bp'&&r.component)).forEach(r=>{
      const date=new Date(r.effectiveDateTime).toLocaleString('en-US',{timeZone:'America/Los_Angeles',dateStyle:'medium',timeStyle:'short'});
      if(r.valueQuantity)row(list,'Pain · '+r.bodySite.text,date,r.valueQuantity.value+'/10');
      else row(list,'Blood pressure',date,r.component.map(c=>c.valueQuantity.value).join('/')+' mmHg');
    });
  }
  byId('view').addEventListener('change',render);render();
}
init().catch(()=>{byId('event-list').textContent='Could not load sample timeline. Please refresh.'});
