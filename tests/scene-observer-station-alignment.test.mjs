import test from 'node:test';
import assert from 'node:assert/strict';
import {matchesFloorReceipt} from '../tools/scene-observer/station-alignment.mjs';

test('restore only confirmed calibration from the same running Quest and floor revision', () => {
    const current = {serial: 'quest', boot: 'boot', pid: '321', session: 'floor', revision: 11};
    const capture = {state: 'complete', alignmentRequired: false, session: 'floor', revision: 11};
    const receipt = {current, capture};
    assert.equal(matchesFloorReceipt(receipt, {...current}), true);
    for (const key of Object.keys(current)) {
        assert.equal(matchesFloorReceipt(receipt, {...current, [key]: 'changed'}), false, key);
    }
    for (const change of [{state: 'cancelled'}, {revision: 10}, {session: 'other'}, {alignmentRequired: undefined}]) {
        assert.equal(matchesFloorReceipt({...receipt, capture: {...capture, ...change}}, current), false);
    }
});
