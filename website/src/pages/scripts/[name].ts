// SPDX-License-Identifier: CC-BY-4.0
/* The repository's Raspberry Pi scripts, served as they are, so a board can
   download them from this site (the Raspberry Pi guide). */
import type { APIRoute } from 'astro';
import { repoText, SERVED_SCRIPTS } from '../../data/raspberry/repo';

export function getStaticPaths() {
  return SERVED_SCRIPTS.map((name) => ({ params: { name } }));
}

export const GET: APIRoute = ({ params }) =>
  new Response(repoText(`scripts/${params.name}`), {
    headers: { 'Content-Type': 'text/x-shellscript; charset=utf-8' },
  });
