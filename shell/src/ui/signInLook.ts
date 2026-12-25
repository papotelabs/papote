// The browser sign-in screen's look (ui/SignIn.tsx), as Tailwind class lists; each written whole.

import { cx } from "./lib/native";
import { FORM_ERROR } from "./look";

/** The screen: the form centred in the window. */
export const SIGNIN_SCREEN = "grid min-block-[100dvh] place-items-center bg-bg p-4";
/** The form: the window's width up to a narrow column. */
export const SIGNIN_FORM = "inline-full max-inline-[24rem]";
/** Why the key was not taken, under its field. */
export const SIGNIN_ERROR = cx(FORM_ERROR, "m-0");
