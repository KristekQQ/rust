const corners=['přední levý','přední pravý','zadní pravý','zadní levý'];
export function floorPrompt(floor,session){
    if(!floor)return 'Čekám na podlahu v Questu';
    if(floor.session!==session)return 'Jiná podlaha · ověř kalibraci iPhonu';
    if(floor.status==='roomUnavailable')return 'Průhled nedostupný · opakuj B';
    if(floor.aligned)return '';
    const n=floor.captured??0,total=floor.total??2;
    if(floor.status==='checkingController' || n===total){
        const done=floor.controllerCaptured??0, count=floor.controllerTargetCount??8;
        return 'Pravý ovladač · '+done+'/'+count+' · podrž v terči a stiskni spoušť';
    }
    return 'Rohy '+n+'/'+total+' · '+corners[n];
}
