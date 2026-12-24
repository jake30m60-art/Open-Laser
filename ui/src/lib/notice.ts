// Notices of the server in the operator's language. Its sentences are fixed
// but for the numbers in them, so those are what the catalog leaves open.
import { t } from '../i18n/index';

export function notice(text: string): string {
  const numbers: string[] = [];
  const sentence = text.replace(/\d+(?:\.\d+)?/g, (number) => `{${numbers.push(number) - 1}}`);
  return t(sentence, ...numbers);
}
