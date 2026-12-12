import {test} from 'node:test';
import assert from 'node:assert/strict';
import {roundMeta} from '../../examples/slot-birds-hunt/observer-round.js';
const round=(introCue,seconds,played=true,resultShown=false)=>
    roundMeta({introCue,seconds,played,resultShown}).state.round;
test('finish at zero even when the last birds are still flying to the scale',()=>{
    assert.deepEqual(round(4,0,false),{duration:64,remaining:64,finished:false});
    assert.equal(round(-1,0,false).finished,true);
    for(const cue of [4,3,2,1])assert.equal(round(cue,0,false).finished,false);
    assert.equal(round(0,60).finished,false);
    assert.equal(round(-1,0.01).finished,false);
    assert.equal(round(-1,0).finished,true);
    assert.equal(round(-1,0,true,true).finished,true);
    assert.equal(round(4,0,true,true).finished,false);
});
