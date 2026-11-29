import Logo from '@/assets/logo.svg'
import LogoMono from '@/assets/logo-mono.svg'
import { resolveApiUrl } from '@/api/branding/api'
import { useBranding } from '@/hooks/use-branding'
import { useTheme } from '@/context/theme-context'
import { themeFamily } from '@/lib/theme'

/**
 * The product mark for the current theme. A customer-uploaded logo always
 * wins and is never recoloured; without one, the neutral theme gets the
 * monochrome mark and every other theme the colour version.
 */
export function useBrandLogo(): string {
  const { logoUrl } = useBranding()
  const { resolvedTheme } = useTheme()

  if (logoUrl) return resolveApiUrl(logoUrl)
  return themeFamily(resolvedTheme) === 'default' ? LogoMono : Logo
}
