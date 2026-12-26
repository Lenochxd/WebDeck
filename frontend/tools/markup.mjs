import { parse } from 'svelte/compiler';
import { parse as parseVue } from 'vue/compiler-sfc';
import { NodeTypes } from '@vue/compiler-dom';
const visibleAttributes = new Set(['aria-label', 'title', 'placeholder', 'label', 'alt']);

export function inspectMarkup(source, relative) {
  const errors = [];
  function inspectVisibleExpression(node, file) {
    if (!node) return;
    if (['Literal', 'StringLiteral'].includes(node.type) && typeof node.value === 'string') {
      if (/[a-zA-Z]/.test(node.value) && !['JavaScript', 'JSON', 'Shell'].includes(node.value))
        errors.push(`${file}: untranslated expression at ${node.start}`);
    } else if (node.type === 'ConditionalExpression') {
      inspectVisibleExpression(node.consequent, file);
      inspectVisibleExpression(node.alternate, file);
    } else if (node.type === 'LogicalExpression') {
      inspectVisibleExpression(node.left, file);
      inspectVisibleExpression(node.right, file);
    } else if (node.type === 'TemplateLiteral') {
      for (const part of node.quasis)
        if (/[a-zA-Z]/.test(part.value.cooked ?? ''))
          errors.push(`${file}: untranslated template text at ${part.start}`);
    }
  }
  function walk(node, file) {
    if (!node || typeof node !== 'object') return;
    if (node.type.endsWith('Directive')) return;
    if (node.type === 'ExpressionTag') inspectVisibleExpression(node.expression, file);
    if (node.type === 'Text') {
      if (/[a-zA-Z]/.test(node.data.trim()))
        errors.push(`${file}: untranslated markup at ${node.start}`);
      return;
    }
    if (node.type === 'Attribute') {
      if (visibleAttributes.has(node.name) && Array.isArray(node.value)) {
        for (const value of node.value) {
          if (value.type === 'ExpressionTag') inspectVisibleExpression(value.expression, file);
          if (value.type === 'Text' && /[a-zA-Z]/.test(value.data))
            errors.push(`${file}: untranslated ${node.name} at ${value.start}`);
        }
      }
      return;
    }
    for (const [key, value] of Object.entries(node)) {
      if (['expression', 'test', 'context', 'index', 'key'].includes(key)) continue;
      if (Array.isArray(value)) for (const child of value) walk(child, file);
      else if (value && typeof value === 'object' && value.type) walk(value, file);
    }
  }
  function walkVue(node, file) {
    if (node.type === NodeTypes.TEXT && /[a-zA-Z]/.test(node.content))
      errors.push(`${file}: untranslated markup at ${node.loc.start.offset}`);
    if (node.type === NodeTypes.INTERPOLATION) inspectVisibleExpression(node.content.ast, file);
    for (const prop of node.props ?? []) {
      if (
        prop.type === NodeTypes.ATTRIBUTE &&
        visibleAttributes.has(prop.name) &&
        /[a-zA-Z]/.test(prop.value?.content ?? '')
      )
        errors.push(`${file}: untranslated ${prop.name} at ${prop.loc.start.offset}`);
      if (prop.name === 'bind' && visibleAttributes.has(prop.arg?.content))
        inspectVisibleExpression(prop.exp?.ast, file);
    }
    for (const child of node.children ?? []) walkVue(child, file);
  }
  if (relative.endsWith('.vue')) {
    const result = parseVue(source, { filename: relative });
    errors.push(...result.errors.map((error) => `${relative}: ${error}`));
    if (result.descriptor.template) walkVue(result.descriptor.template.ast, relative);
  } else walk(parse(source, { modern: true }).fragment, relative);
  return errors;
}
