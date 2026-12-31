export type Preferences={unitSystem:'metric'|'imperial';timezone:string};
export function validTimezone(s:string){try{new Intl.DateTimeFormat('en-US',{timeZone:s});return !/^[+-]/.test(s)}catch{return false}}
export function displayDate(s:string,p:Preferences){const d=new Date(s);return Number.isFinite(d.getTime())?d.toLocaleString(undefined,{timeZone:p.timezone}):'Time not supplied'}
export function displayMeasurement(value:number,unit:string,p:Preferences):{value:number;unit:string}{
 const metric=p.unitSystem==='metric';
 if(metric){switch(unit){case 'lb':return {value:value*.45359237,unit:'kg'};case 'in':return {value:value*2.54,unit:'cm'};case 'ft':return {value:value*30.48,unit:'cm'};case 'F':return {value:(value-32)*5/9,unit:'C'};case 'mg/dL':return {value:value/18.0182,unit:'mmol/L'};case 'fl oz':return {value:value*29.5735295625,unit:'mL'}}}
 else{switch(unit){case 'kg':return {value:value/.45359237,unit:'lb'};case 'cm':return {value:value/2.54,unit:'in'};case 'C':return {value:value*9/5+32,unit:'F'};case 'mmol/L':return {value:value*18.0182,unit:'mg/dL'};case 'mL':return {value:value/29.5735295625,unit:'fl oz'}}}
 return {value,unit};
}
export function formatMeasurement(value:number,unit:string,p:Preferences){
 const d=displayMeasurement(value,unit,p);
 const round=(x:number)=>new Intl.NumberFormat('en-US',{maximumFractionDigits:2,useGrouping:false}).format(x);
 if(d.unit==='in'&&p.unitSystem==='imperial'){const inches=Math.round(d.value*10)/10;const ft=Math.floor(inches/12);return ft>0?ft+' ft '+round(inches-ft*12)+' in':round(inches)+' in'}
 return round(d.value)+' '+d.unit;
}
export function orderedUnits(units:string[],p:Preferences){
 const preferred=p.unitSystem==='metric'?['kg','cm','C','mmol/L','mL']:['lb','in','F','mg/dL','fl oz'];
 return [...units].sort((a,b)=>Number(preferred.includes(b))-Number(preferred.includes(a)));
}
function parts(d:Date, zone:string){
 const values=Object.fromEntries(new Intl.DateTimeFormat('en-CA',{timeZone:zone,year:'numeric',month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit',second:'2-digit',hourCycle:'h23'}).formatToParts(d).map(p=>[p.type,p.value]));
 return values.year+'-'+values.month+'-'+values.day+'T'+values.hour+':'+values.minute+':'+values.second;
}
export const zonedNow=(zone:string)=>parts(new Date(),zone).slice(0,16);
// Resolve wall time using candidate offsets on either side of the proposed local instant.
// A nonexistent or ambiguous DST time is not silently shifted or guessed.
export function zonedTimestamp(local:string,zone:string,explicitOffset?:string){
 if(!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/.test(local)||!validTimezone(zone)) throw Error('Choose a valid local time and timezone');
 const wall=local+':00',target=Date.parse(wall+'Z');
 if(!Number.isFinite(target)||new Date(target).toISOString().slice(0,19)!==wall)throw Error('Invalid calendar time');
 const offsets=new Set<number>();
 for(const h of [-48,-24,-12,0,12,24,48]){
  const sample=target+h*3600000; offsets.add(Date.parse(parts(new Date(sample),zone)+'Z')-sample);
 }
 const candidates=[...offsets].filter(o=>parts(new Date(target-o),zone)===wall).map(o=>{const m=o/60000;return (m<0?'-':'+')+String(Math.floor(Math.abs(m)/60)).padStart(2,'0')+':'+String(Math.abs(m)%60).padStart(2,'0')});
 if(explicitOffset){if(!candidates.includes(explicitOffset))throw Error('Offset does not match this local time and timezone');return wall+explicitOffset}
 if(candidates.length!==1)throw Error(candidates.length?'Ambiguous local time. Enter an explicit UTC offset ('+candidates.join(' or ')+').':'This local time does not exist due to a timezone transition. Choose another time.');
 return wall+candidates[0];
}
