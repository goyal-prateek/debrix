import { z } from 'zod'

export const FRAMEWORK_OTHER = 'Other' as const

export const FRAMEWORK_OPTIONS = [
  'LangChain',
  'LlamaIndex',
  'Vercel AI SDK',
  'OpenAI Agents SDK',
  'Anthropic / Claude Agent SDK',
  'Pydantic AI',
  'CrewAI',
  'Mastra',
  'Custom / none of these',
  FRAMEWORK_OTHER,
] as const

export type FrameworkOption = (typeof FRAMEWORK_OPTIONS)[number]

export const waitlistSchema = z
  .object({
    email: z
      .string({ required_error: 'Enter your work email.' })
      .trim()
      .email('Enter a valid work email.'),
    building: z
      .string({ required_error: 'Tell us what you’re building.' })
      .trim()
      .min(2, 'Tell us a bit more about what you’re building.')
      .max(200, 'Keep this under 200 characters.'),
    frameworks: z
      .array(z.enum(FRAMEWORK_OPTIONS))
      .min(1, 'Select at least one framework.'),
    frameworkOther: z.string().trim().max(120).optional().or(z.literal('')),
    debuggingPain: z
      .string({ required_error: 'Share your biggest debugging pain.' })
      .trim()
      .min(10, 'Add a bit more detail (at least 10 characters).')
      .max(2000, 'Keep this under 2000 characters.'),
    designPartnerInterview: z.boolean({
      required_error: 'Please choose yes or no.',
      invalid_type_error: 'Please choose yes or no.',
    }),
  })
  .superRefine((data, ctx) => {
    if (data.frameworks.includes(FRAMEWORK_OTHER)) {
      const other = data.frameworkOther?.trim() ?? ''
      if (other.length < 2) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ['frameworkOther'],
          message: 'Specify the other framework.',
        })
      }
    }
  })

export type WaitlistInput = z.infer<typeof waitlistSchema>

/** Payload sent to api.debrix.io */
export type WaitlistPayload = WaitlistInput & {
  source: 'debrix-landing'
  frameworkOther?: string
}

export function toWaitlistPayload(data: WaitlistInput): WaitlistPayload {
  const otherSelected = data.frameworks.includes(FRAMEWORK_OTHER)
  const frameworkOther = data.frameworkOther?.trim()

  return {
    email: data.email.trim(),
    building: data.building.trim(),
    frameworks: data.frameworks,
    ...(otherSelected && frameworkOther
      ? { frameworkOther }
      : {}),
    debuggingPain: data.debuggingPain.trim(),
    designPartnerInterview: data.designPartnerInterview,
    source: 'debrix-landing',
  }
}
