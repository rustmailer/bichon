//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

import { useTranslation } from 'react-i18next'
import { Check, ExternalLink, FileText, Minus } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { useEdition } from '@/hooks/use-edition'

const SITE = 'https://bichon.rustmailer.com'

/**
 * Outbound links carry UTM parameters instead of in-product callbacks: the
 * Community build stays free of telemetry, and the website can still attribute
 * the visits that started here.
 */
const WEBUI_UTM = 'utm_source=bichon_community&utm_medium=webui'
const LINKS = {
  pricing: `${SITE}/pricing?${WEBUI_UTM}&utm_campaign=editions_pricing`,
  docs: `${SITE}/docs/editions?${WEBUI_UTM}&utm_campaign=editions_docs`,
  desktop: `${SITE}/desktop?${WEBUI_UTM}&utm_campaign=editions_desktop`,
  releases:
    'https://github.com/rustmailer/bichon-pro-release/releases/latest',
}

type Cell = boolean | string

function CellValue({ value }: { value: Cell }) {
  if (value === true) {
    return <Check className='mx-auto h-4 w-4 text-primary' aria-hidden />
  }
  if (value === false) {
    return <Minus className='mx-auto h-4 w-4 text-muted-foreground/50' aria-hidden />
  }
  return <span className='text-xs font-medium'>{value}</span>
}

/**
 * Admin-only overview of the editions, shown on Community servers only.
 *
 * Deliberately a settings page rather than a banner or popup: the Community
 * edition is a complete product, and only an administrator who opens this
 * page sees what Pro and Enterprise add. Links point at the public website
 * with UTM tags; nothing is reported from the server.
 */
export default function EditionsPage() {
  const { t } = useTranslation()
  const { version } = useEdition()

  const rows: Array<{
    feature: string
    community: Cell
    pro: Cell
    enterprise: Cell
    highlight?: boolean
  }> = [
    {
      feature: t(
        'editions.core',
        'Core archiving — IMAP sync, full-text search, storage, backup, import/export, WebUI, REST API'
      ),
      community: true,
      pro: true,
      enterprise: true,
    },
    {
      feature: t('editions.storageAccounts', 'Storage accounts'),
      community: t('editions.unlimited', 'Unlimited'),
      pro: t('editions.tieredByAccounts', 'By account tier'),
      enterprise: t('editions.tieredByAccounts', 'By account tier'),
    },
    {
      feature: t(
        'editions.attachmentSearch',
        'Attachment full-text search (PDF / Word)'
      ),
      community: false,
      pro: true,
      enterprise: true,
    },
    {
      feature: t(
        'editions.documentsHighlightTitle',
        'Document library & e-invoice extraction'
      ),
      community: false,
      pro: true,
      enterprise: true,
      highlight: true,
    },
    {
      feature: t('navigation.auditLog', 'Audit log'),
      community: false,
      pro: true,
      enterprise: true,
    },
    {
      feature: t('navigation.integrity', 'Integrity'),
      community: false,
      pro: true,
      enterprise: true,
    },
    {
      feature: t('navigation.analytics', 'Analytics'),
      community: false,
      pro: true,
      enterprise: true,
    },
    {
      feature: t(
        'editions.ssoLdap',
        'OIDC single sign-on & LDAP / AD sign-in'
      ),
      community: false,
      pro: true,
      enterprise: true,
    },
    {
      feature: t('editions.imapServer', 'Built-in read-only IMAP server'),
      community: false,
      pro: true,
      enterprise: true,
    },
    {
      feature: t('settings.sidebar.mcp', 'AI access (MCP)'),
      community: false,
      pro: true,
      enterprise: true,
    },
    {
      feature: t(
        'editions.complianceSuite',
        'Compliance suite — legal hold, retention locks, GDPR erasure, evidence pack, SIEM forwarding'
      ),
      community: false,
      pro: false,
      enterprise: true,
    },
    {
      feature: t(
        'editions.dualControl',
        'Dual control, break-glass & compliance officer role'
      ),
      community: false,
      pro: false,
      enterprise: true,
    },
    {
      feature: t('settings.sidebar.journal', 'SMTP journaling'),
      community: false,
      pro: false,
      enterprise: true,
    },
  ]

  return (
    <div className='w-full space-y-4'>
      <Card>
        <CardHeader className='flex flex-row items-center gap-3 border-b bg-muted/20 px-5 py-4'>
          <div className='rounded-md bg-primary/10 p-1.5'>
            <FileText className='h-3.5 w-3.5 text-primary' />
          </div>
          <div className='space-y-0.5'>
            <CardTitle className='text-sm font-semibold'>
              {t('editions.currentEdition', 'Current edition')}
            </CardTitle>
            <CardDescription className='text-[11px]'>
              {t(
                'editions.notTrial',
                'Community is not a trial of Pro — it is a complete, actively maintained open-source product.'
              )}
            </CardDescription>
          </div>
        </CardHeader>
        <CardContent className='space-y-3 px-5 py-4'>
          <div className='flex flex-wrap items-center gap-2'>
            <Badge variant='secondary'>Bichon Community</Badge>
            {version && (
              <span className='text-xs text-muted-foreground'>v{version}</span>
            )}
          </div>
          <p className='text-sm leading-relaxed text-muted-foreground'>
            {t(
              'editions.intro',
              'Pro and Enterprise add capabilities for organizations on the same core and data format — switching editions means replacing the binary against the same data root, not migrating data.'
            )}
          </p>
        </CardContent>
      </Card>

      <Card className='border-primary/30 bg-primary/[0.03]'>
        <CardContent className='flex gap-3 px-5 py-4'>
          <div className='mt-0.5 shrink-0 rounded-md bg-primary/10 p-1.5'>
            <FileText className='h-4 w-4 text-primary' />
          </div>
          <div className='space-y-1'>
            <div className='flex flex-wrap items-center gap-2'>
              <span className='text-sm font-semibold text-foreground'>
                {t(
                  'editions.documentsHighlightTitle',
                  'Document library & e-invoice extraction'
                )}
              </span>
              <Badge>Pro · Enterprise · Desktop Pro</Badge>
            </div>
            <p className='text-xs leading-relaxed text-muted-foreground'>
              {t(
                'editions.documentsHighlight',
                'Finds invoices in archived attachments and extracts supplier, VAT ID, dates and totals — including EN 16931 (UBL/CII), German XRechnung, ZUGFeRD / Factur-X and Brazilian NF-e. Tags, search and ZIP/CSV export included.'
              )}
            </p>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader className='border-b bg-muted/20 px-5 py-4'>
          <CardTitle className='text-sm font-semibold'>
            {t('editions.comparison', 'Edition comparison')}
          </CardTitle>
        </CardHeader>
        <CardContent className='px-0 py-0'>
          <div className='overflow-x-auto'>
            <table className='w-full text-left text-xs'>
              <thead>
                <tr className='border-b text-muted-foreground'>
                  <th className='px-5 py-2.5 font-medium'>
                    {t('editions.feature', 'Feature')}
                  </th>
                  <th className='px-3 py-2.5 text-center font-medium'>
                    Community
                  </th>
                  <th className='px-3 py-2.5 text-center font-medium'>Pro</th>
                  <th className='px-3 py-2.5 text-center font-medium'>
                    Enterprise
                  </th>
                </tr>
              </thead>
              <tbody>
                {rows.map((row) => (
                  <tr
                    key={row.feature}
                    className={
                      row.highlight
                        ? 'border-b bg-primary/[0.04] last:border-b-0'
                        : 'border-b last:border-b-0'
                    }
                  >
                    <td
                      className={
                        row.highlight
                          ? 'px-5 py-2.5 font-medium text-foreground'
                          : 'px-5 py-2.5'
                      }
                    >
                      {row.feature}
                    </td>
                    <td className='px-3 py-2.5 text-center'>
                      <CellValue value={row.community} />
                    </td>
                    <td className='px-3 py-2.5 text-center'>
                      <CellValue value={row.pro} />
                    </td>
                    <td className='px-3 py-2.5 text-center'>
                      <CellValue value={row.enterprise} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader className='border-b bg-muted/20 px-5 py-4'>
          <CardTitle className='text-sm font-semibold'>
            {t('editions.learnMore', 'Learn more')}
          </CardTitle>
        </CardHeader>
        <CardContent className='space-y-4 px-5 py-4'>
          <p className='text-xs leading-relaxed text-muted-foreground'>
            {t(
              'editions.pricingNote',
              'Pro and Enterprise are licensed by account-count tier — 1–10 up to 200–299 accounts, with larger deployments quoted individually. Storage and archived message volume are not metered in any edition.'
            )}
          </p>
          <p className='text-xs leading-relaxed text-muted-foreground'>
            {t(
              'editions.trialNote',
              'Pro and Enterprise start a 30-day trial with no license required — replace the binary against the same data root. Binaries are published on GitHub and as the rustmailer/bichon-pro and rustmailer/bichon-enterprise Docker images.'
            )}
          </p>
          <p className='text-xs leading-relaxed text-muted-foreground'>
            {t(
              'editions.desktopNote',
              'Bichon Desktop is a separate single-user app for Windows and macOS — free by default, with a 14-day Pro trial and an optional one-time license.'
            )}
          </p>
          <div className='flex flex-wrap gap-2'>
            <ExternalButton href={LINKS.pricing} label={t('editions.viewPricing', 'View pricing')} />
            <ExternalButton
              href={LINKS.docs}
              label={t('editions.compareDocs', 'Compare editions in the docs')}
            />
            <ExternalButton
              href={LINKS.releases}
              label={t('editions.downloadPro', 'Download Pro / Enterprise')}
            />
            <ExternalButton
              href={LINKS.desktop}
              label={t('editions.desktopPage', 'Bichon Desktop')}
            />
          </div>
        </CardContent>
      </Card>
    </div>
  )
}

function ExternalButton({ href, label }: { href: string; label: string }) {
  return (
    <a
      href={href}
      target='_blank'
      rel='noopener noreferrer'
      className='inline-flex h-8 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-xs font-medium transition-colors hover:bg-muted'
    >
      {label}
      <ExternalLink className='h-3 w-3' aria-hidden />
    </a>
  )
}
