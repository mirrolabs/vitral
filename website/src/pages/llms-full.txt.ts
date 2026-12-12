// SPDX-License-Identifier: CC-BY-4.0
// /llms-full.txt: /llms.txt with the questions and the guides in full.
import type { APIRoute } from 'astro';
import { llmsFull } from '../data/llms';

export const GET: APIRoute = () =>
  new Response(llmsFull(), { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
