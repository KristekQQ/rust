import {test} from 'node:test';
import assert from 'node:assert/strict';
import {floorPrompt} from '../../examples/slot-birds-hunt/observer-floor.js';
test('four corners continue through both rear corners and eight grips',()=>{
 const f={session:'room',total:4,aligned:false};
 for(const [captured,name] of ['přední levý','přední pravý','zadní pravý','zadní levý'].entries())
    assert.equal(floorPrompt({...f,captured},'room'),'Rohy '+captured+'/4 · '+name);
 for(let i=0;i<8;i++)assert.ok(floorPrompt({...f,captured:4,controllerCaptured:i},'room').includes(i+'/8'));
 assert.equal(floorPrompt({...f,aligned:true},'room'),'');
 assert.match(floorPrompt({...f,aligned:true},'other'),/Jiná podlaha/);
});
