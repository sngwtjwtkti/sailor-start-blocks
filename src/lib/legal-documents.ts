import { z } from 'zod';

export const legalEditSchema = z.object({
  slug: z.enum(['terms','privacy']),
  title: z.string().trim().min(1).max(160),
  body: z.string().max(200000),
  published: z.boolean(),
  updatedAt: z.string().datetime({offset:true}),
}).strict().refine(value => !value.published || Boolean(value.body.trim()),{
  message:'Add your policy text before publishing.',path:['body'],
});

export function escapeLegalText(value: string): string {
  return value.replace(/[&<>"']/g,char => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[char] ?? char));
}