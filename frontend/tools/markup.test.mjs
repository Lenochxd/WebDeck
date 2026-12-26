import assert from 'node:assert/strict';
import { test } from 'node:test';
import { inspectMarkup } from './markup.mjs';

test('Vue checks visible text, accessible labels, bindings and conditional strings', () => {
  const source = `<template>
    <button aria-label="Continue">{{ ready ? 'Next' : t('common.back') }}</button>
    <input :placeholder="'Device name'">
    <span>Remember device</span>
  </template>`;
  const errors = inspectMarkup(source, 'Pairing.vue');
  assert.equal(errors.length, 4);
  assert.match(errors[0], /untranslated aria-label/);
  assert.match(errors[1], /untranslated expression/);
  assert.match(errors[2], /untranslated expression/);
  assert.match(errors[3], /untranslated markup/);
});

test('both template parsers accept translated labels and technical attributes', () => {
  assert.deepEqual(
    inspectMarkup(
      `<template><button type="submit" :title="t('common.save')">{{ t('common.save') }}</button></template>`,
      'Save.vue',
    ),
    [],
  );
  assert.deepEqual(
    inspectMarkup(
      `<button type="submit" title={t('common.save')}>{t('common.save')}</button>`,
      'Save.svelte',
    ),
    [],
  );
});
