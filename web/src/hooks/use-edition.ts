import axiosInstance from '@/api/axiosInstance'
import { useQuery } from '@tanstack/react-query'

export interface DesktopLicenseInfo {
  machine_code: string
  /** `free`, `trial`, or `pro`. */
  plan: string
  /** Whether Pro capabilities are unlocked (paid licence or running trial). */
  pro_active: boolean
  /** Free plan and the one-time 14-day Pro trial has not been started yet. */
  trial_available?: boolean
  /** The one-time Pro trial was started and has ended. */
  trial_expired?: boolean
  trial_days_remaining: number | null
  /** Informational only: updates are included in every plan. */
  updates_until: number | null
  message: string | null
}

export interface EditionInfo {
  edition: 'community' | 'pro' | 'enterprise'
  version: string
  sso_enabled: boolean
  ldap_enabled: boolean
  siem_enabled: boolean
  approval_enabled: boolean
  /** False when a Pro/Enterprise administrator turned update checks off.
   *  Community always reports true. */
  check_updates: boolean
  /** Document library (e-invoices first). True when the library is switched
   *  on for active Pro/Enterprise and Desktop builds; omitted by older
   *  servers. */
  documents?: boolean
  /** Desktop only: Pro plan unlocked (paid licence or 14-day trial). */
  desktop_pro?: boolean
  /** Server builds only: "pro" or "enterprise" — the edition this binary runs
   *  as, even after a trial expires and `edition` falls back to "community". */
  server_edition?: 'pro' | 'enterprise'
  /** Server builds only: the trial ran out and no valid license is installed. */
  trial_expired?: boolean
  desktop_plan?: string
  desktop_trial_available?: boolean
  desktop_trial_expired?: boolean
  /** Desktop: Pro features that produce/modify data are writable. */
  documents_write?: boolean
  /** Desktop: new attachment text is being extracted/indexed. */
  attachment_text_indexing?: boolean
  /** True when served by the embedded desktop build (field omitted otherwise).
   *  Hides login and multi-user administration surfaces; all other features
   *  stay available. */
  desktop?: boolean
  desktop_license?: DesktopLicenseInfo
}

/** Product name for the running edition. A customer's configured branding
 *  still takes precedence where it is shown. */
export function editionBrandName(edition: EditionInfo['edition']): string {
  switch (edition) {
    case 'enterprise':
      return 'Bichon Enterprise'
    case 'pro':
      return 'Bichon Pro'
    default:
      return 'Bichon'
  }
}

async function fetchEdition(): Promise<EditionInfo> {
  const { data } = await axiosInstance.get<EditionInfo>('api/v1/features')
  return data
}

export function useEdition() {
  const { data } = useQuery({
    queryKey: ['edition'],
    queryFn: fetchEdition,
    staleTime: Infinity,
    retry: 1,
  })

  return {
    /** True until the first `/features` response arrives. Callers that
     *  redirect or hide whole pages must wait for this, or they will treat a
     *  Pro server as Community during the first render. */
    isLoading: data === undefined,
    isPro: data?.edition === 'pro' || data?.edition === 'enterprise',
    isEnterprise: data?.edition === 'enterprise',
    edition: data?.edition ?? 'community',
    /** Server builds only: Pro/Enterprise binary, regardless of whether the
     *  license or trial is currently active. Keeps the License page reachable
     *  after a trial expires so a license can be installed. */
    canManageLicense:
      data?.server_edition === 'pro' || data?.server_edition === 'enterprise',
    serverEdition: data?.server_edition ?? 'community',
    /** Server builds only: trial ended without a license; drives the admin
     *  banner that replaced the silent drop to community mode. */
    serverTrialExpired: data?.trial_expired ?? false,
    version: data?.version ?? '',
    ssoEnabled: data?.sso_enabled ?? false,
    ldapEnabled: data?.ldap_enabled ?? false,
    siemEnabled: data?.siem_enabled ?? false,
    approvalEnabled: data?.approval_enabled ?? false,
    /** Defaults to false until `/features` answers, so the star button never
     *  fires a GitHub request before the switch is known. */
    checkUpdates: data?.check_updates ?? false,
    documentsEnabled:
      data?.documents ??
      (data?.edition === 'pro' ||
        data?.edition === 'enterprise' ||
        (data?.desktop ?? false)),
    documentsWritable: data?.documents_write ?? !(data?.desktop ?? false),
    isDesktop: data?.desktop ?? false,
    /** Desktop only: Pro plan (paid licence or trial) is active. Always false
     *  on the community/Pro server. */
    isDesktopPro: data?.desktop_pro ?? false,
    desktopPlan: data?.desktop_plan ?? null,
    desktopTrialAvailable:
      data?.desktop_license?.trial_available ??
      data?.desktop_trial_available ??
      false,
    desktopTrialExpired:
      data?.desktop_license?.trial_expired ??
      data?.desktop_trial_expired ??
      false,
    desktopLicense: data?.desktop_license ?? null,
  } as const
}
