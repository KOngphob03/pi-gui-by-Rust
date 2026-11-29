import { cva, type VariantProps } from 'class-variance-authority'
import type { ComponentProps } from 'react'
import { twMerge } from 'tailwind-merge'

const button = cva('button', {
  variants: { variant: { primary: 'button-primary', outline: 'button-outline', ghost: 'button-ghost' },
    size: { default: '', icon: 'button-icon', small: 'button-small' } },
  defaultVariants: { variant: 'outline', size: 'default' },
})

type Props = ComponentProps<'button'> & VariantProps<typeof button>

export function Button({ className, variant, size, type = 'button', ...props }: Props) {
  return <button type={type} className={twMerge(button({ variant, size }), className)} {...props} />
}
