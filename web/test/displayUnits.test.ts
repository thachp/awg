import assert from 'node:assert/strict';
import {test} from 'node:test';
import {displayMeasurement,formatMeasurement,zonedTimestamp,orderedUnits} from '../src/displayUnits.ts';
const metric={unitSystem:'metric',timezone:'UTC'} as const;
const imperial={unitSystem:'imperial',timezone:'America/Los_Angeles'} as const;
test('unit conversions and display do not mutate original',()=>{
 assert.ok(Math.abs(displayMeasurement(100,'lb',metric).value-45.359237)<1e-8);
 assert.equal(formatMeasurement(182.88,'cm',imperial),'6 ft 0 in');
 assert.equal(formatMeasurement(98.6,'F',metric),'37 C');
 assert.ok(Math.abs(displayMeasurement(180.182,'mg/dL',metric).value-10)<1e-8);
 assert.deepEqual(orderedUnits(['lb','kg'],metric),['kg','lb']);
 assert.equal(formatMeasurement(70,'in',imperial),'5 ft 10 in');
});
test('timezone entry preserves offset and rejects ambiguous or nonexistent time',()=>{
 assert.equal(zonedTimestamp('2026-12-30T17:00','America/Los_Angeles'),'2026-12-30T17:00:00-08:00');
 assert.equal(zonedTimestamp('2026-07-01T17:00','America/Los_Angeles'),'2026-07-01T17:00:00-07:00');
 assert.throws(()=>zonedTimestamp('2026-03-08T02:30','America/Los_Angeles'),/does not exist/);
 assert.throws(()=>zonedTimestamp('2026-11-01T01:30','America/Los_Angeles'),/Ambiguous/);
 assert.equal(zonedTimestamp('2026-11-01T01:30','America/Los_Angeles','-07:00'),'2026-11-01T01:30:00-07:00');
 assert.throws(()=>zonedTimestamp('2026-11-01T01:30','America/Los_Angeles','-06:00'),/does not match/);
 assert.throws(()=>zonedTimestamp('2026-02-30T01:30','UTC'),/Invalid calendar/);
});
