// SPDX-License-Identifier: CC-BY-4.0
// /llms.txt: Vitral for language models and assistants (src/data/llms.ts).
import type { APIRoute } from 'astro';
import { llms } from '../data/llms';

export const GET: APIRoute = () =>
  new Response(llms(), { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
