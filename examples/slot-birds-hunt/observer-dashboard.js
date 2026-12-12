const frame=document.querySelector('#observer');
const notice=document.querySelector('#notice');
const metrics=document.querySelectorAll('.metrics>div');
const counts=metrics[1].querySelector('strong');
const calibration=document.querySelector('[data-calibration-feed="mobile"]');
if(calibration){
    const station=await fetch('/camera/config').then(r=>r.json()).catch(()=>null);
    if(station?.calibrationUrl)calibration.href=station.calibrationUrl;
    else calibration.remove();
}
document.querySelector('.prototype').textContent='SLOT BIRDS';
notice.textContent='Čekám na připojení brýlí.';
const stats=document.querySelector('#telemetry');
stats.hidden=false;
stats.className='notice';
stats.querySelector('dl').style.cssText='display:grid;grid-template-columns:max-content auto;gap:4px 12px';
window.addEventListener('message',event=>{
    if(event.source!==frame.contentWindow || event.origin!==location.origin || event.data.type!=='birds-status')return;
    const {birds,caught,hands,info,values}=event.data;
    const fields=counts.querySelectorAll('b');
    for(const [i,n] of [birds,caught,hands,1].entries())fields[i].textContent=n;
    notice.textContent=info;
    for(const field of stats.querySelectorAll('[data-stat]'))field.textContent=values[field.dataset.stat]??'—';
});
