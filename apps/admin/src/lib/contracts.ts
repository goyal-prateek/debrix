import { z } from "zod";

const rfc3339 = z.string().datetime({ offset: true });
export const AdminAccessLevelSchema = z.enum(["OWNER", "ADMIN"]);

export const AdminSessionSchema = z.object({
  authenticated: z.literal(true),
  adminId: z.string().uuid(),
  email: z.string().email(),
  accessLevel: AdminAccessLevelSchema,
  expiresAt: rfc3339,
});

export type AdminSession = z.infer<typeof AdminSessionSchema>;
export type AdminAccessLevel = z.infer<typeof AdminAccessLevelSchema>;

export const AdminPrincipalStateSchema = z.enum([
  "INVITED",
  "ACTIVE",
  "REVOKED",
]);

export const AdminPrincipalSchema = z.object({
  adminId: z.string().uuid(),
  email: z.string().email(),
  role: z.literal("debrix-admin"),
  accessLevel: AdminAccessLevelSchema,
  state: AdminPrincipalStateSchema,
  version: z.number().int().min(1),
  invitedAt: rfc3339.nullable(),
  activatedAt: rfc3339.nullable(),
  revokedAt: rfc3339.nullable(),
  createdAt: rfc3339,
  updatedAt: rfc3339,
});

export type AdminPrincipal = z.infer<typeof AdminPrincipalSchema>;

export const AdminPrincipalListSchema = z.object({
  data: z.array(AdminPrincipalSchema).max(100),
  page: z.number().int().min(1),
  pageSize: z.number().int().min(1).max(100),
  totalItems: z.number().int().min(0),
  totalPages: z.number().int().min(0),
});

export type AdminPrincipalList = z.infer<typeof AdminPrincipalListSchema>;

export const AdminEmailAcceptedSchema = z.object({
  accepted: z.literal(true),
});

export const AdminRecoveryCapabilitySchema = z.object({
  recoveryReady: z.literal(true),
  expiresAt: rfc3339,
});

export type AdminRecoveryCapability = z.infer<
  typeof AdminRecoveryCapabilitySchema
>;

export const InvitationStateSchema = z.enum([
  "ACTIVE",
  "CLAIMED",
  "EXPIRED",
  "REVOKED",
]);

export type InvitationState = z.infer<typeof InvitationStateSchema>;

export const InvitationSchema = z.object({
  inviteId: z.string().uuid(),
  state: InvitationStateSchema,
  deviceLimit: z.number().int().min(1).max(100),
  expiresAt: rfc3339,
  createdAt: rfc3339,
  claimedAt: rfc3339.nullable(),
  revokedAt: rfc3339.nullable(),
  createdBy: z.string().min(1).max(320),
});

export type Invitation = z.infer<typeof InvitationSchema>;

export const CreatedInvitationSchema = InvitationSchema.extend({
  invitationUrl: z
    .string()
    .url()
    .refine((value) => value.startsWith("https://"), "Invitation URL must use HTTPS"),
});

export type CreatedInvitation = z.infer<typeof CreatedInvitationSchema>;

export const InvitationListSchema = z.object({
  data: z.array(InvitationSchema),
  page: z.number().int().min(1),
  pageSize: z.number().int().min(1).max(100),
  totalItems: z.number().int().min(0),
  totalPages: z.number().int().min(0),
});

export type InvitationList = z.infer<typeof InvitationListSchema>;

export const WAITLIST_STATUSES = [
  "NEW",
  "CONTACTED",
  "DEMO_SCHEDULED",
  "DEMO_COMPLETED",
  "INVITED",
  "ONBOARDED",
  "CLOSED",
] as const;

export type WaitlistStatus = (typeof WAITLIST_STATUSES)[number];

export const WaitlistStatusSchema = z.enum(WAITLIST_STATUSES);

export const WaitlistSummarySchema = z.object({
  waitlistId: z.string().min(1).max(128),
  email: z.string().email(),
  building: z.string().max(10_000),
  frameworks: z.array(z.string().max(256)).max(100),
  designPartnerInterview: z.boolean(),
  status: WaitlistStatusSchema,
  demoAt: rfc3339.nullable(),
  adminVersion: z.number().int().min(0),
  createdAt: rfc3339,
  updatedAt: rfc3339,
});

export type WaitlistSummary = z.infer<typeof WaitlistSummarySchema>;

export const WaitlistActivitySchema = z.object({
  activityId: z.string().min(1).max(128),
  kind: z.enum(["NOTE", "ADMIN_UPDATE"]),
  note: z.string().max(4000).nullable(),
  fromStatus: WaitlistStatusSchema.nullable(),
  toStatus: WaitlistStatusSchema.nullable(),
  fromDemoAt: rfc3339.nullable(),
  toDemoAt: rfc3339.nullable(),
  actorId: z.string().uuid(),
  actorEmail: z.string().email(),
  createdAt: rfc3339,
});

export type WaitlistActivity = z.infer<typeof WaitlistActivitySchema>;

export const WaitlistDetailSchema = WaitlistSummarySchema.extend({
  frameworkOther: z.string().max(256).nullable(),
  debuggingPain: z.string().max(20_000),
  source: z.string().max(256),
  timeline: z.array(WaitlistActivitySchema).max(200),
});

export type WaitlistDetail = z.infer<typeof WaitlistDetailSchema>;

export const WaitlistListSchema = z.object({
  data: z.array(WaitlistSummarySchema).max(100),
  page: z.number().int().min(1),
  pageSize: z.number().int().min(1).max(100),
  totalItems: z.number().int().min(0),
  totalPages: z.number().int().min(0),
});

export type WaitlistList = z.infer<typeof WaitlistListSchema>;
