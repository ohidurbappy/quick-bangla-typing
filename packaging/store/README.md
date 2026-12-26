# Publishing in the Microsoft Store

| | |
|---|---|
| [`listing-en-us.md`](listing-en-us.md), [`listing-bn-bd.md`](listing-bn-bd.md) | the text of the Store page |
| [`images/`](images) | screenshots and logos, made by `draw-listing.mjs`; `app-tile-300.png` by `../windows/draw-assets.mjs` |
| [`../../privacy.html`](../../privacy.html) | the privacy policy, online once it is pushed |
| [`../windows/`](../windows) | what becomes the package: manifest, icons, `build.ps1` |

## Once

1. **Open a developer account** at <https://storedeveloper.microsoft.com>. It is free. Microsoft wants a *company*
   account from a business, from anybody who publishes as part of their trade, and where the publisher name looks like
   that of a business, as Cubicbits may. A company has to be verified, and an individual account cannot be turned into
   one later. Give **Cubicbits** as the publisher display name.
2. **Reserve the name**: *Apps and games → New product → MSIX or PWA app*, then “Bangla Keyboard”. Names are unique, and
   this one may be gone. If so, reserve another, such as “Cubicbits Bangla Keyboard”, and use it as `DisplayName` in the
   next step and as the product name in both listings. A reservation lasts three months.
3. **Copy the identity**: *Product management → Product identity* shows three values. Put them into
   [`identity.psd1`](../windows/identity.psd1) exactly as they are, and commit it. They are not secret.
4. **Push**, so that <https://ohidurbappy.github.io/bangla-keyboard/privacy.html> opens.

## For every version

1. Raise `version` in `Cargo.toml` and run `cargo check`, so that `Cargo.lock` follows. The Store does not take the same
   number twice.
2. Build the package, in PowerShell 7:

   ```powershell
   ./packaging/windows/build.ps1 -ForStore      # dist\BanglaKeyboard_<version>_x64.msix
   ```

   It is not signed. The Store does that, so no certificate has to be bought.
3. **Try it installed**, on a PC where you are administrator, with *Developer Mode* on (Settings → System → For
   developers). Unpacked files can be installed without a signature:

   ```powershell
   Add-AppxPackage -Register target\package\content\AppxManifest.xml
   Get-AppxPackage *BanglaKeyboard* | Remove-AppxPackage                 # afterwards
   ```

   First quit a copy that is already running, and rename `%APPDATA%\BanglaKeyboard` for the time being: the app goes on
   with what it finds there, and then opens the tools instead of the help. Then check that the first start opens the help, that typing works in
   Notepad and in the search of the Start menu, that *Start with Windows* survives signing out and in, and that
   uninstalling leaves nothing in the Start menu.
4. Run the **Windows App Certification Kit**, which comes with the Windows SDK, on the installed app. The Store runs the
   same tests.
5. Fill in the submission as below, and choose *Submit to the Store*. Certification takes up to three working days.

## What to enter

**Pricing and availability:** all markets, public, free, no trial.

**Properties**

| Field | Value |
|---|---|
| Category | Productivity |
| Secondary category | Utilities + tools |
| Accesses, collects or transmits personal information? | Yes. The app sees what is typed, though it sends nothing |
| Privacy policy URL | `https://ohidurbappy.github.io/bangla-keyboard/privacy.html` |
| Website | `https://ohidurbappy.github.io/bangla-keyboard/` |
| Support contact info | `https://github.com/ohidurbappy/bangla-keyboard/issues`, or an e-mail address. It is shown to everybody |
| Purchases outside the Store | no |
| Tested to meet accessibility guidelines | leave it off: nobody has tested this with Narrator and the other tools it asks for |
| Can be installed to other drives | yes |
| Include data in backups to OneDrive | **turn it off**: the data are words somebody has typed, and we say they stay on the device |
| System requirements | Keyboard: minimum |

**Age ratings:** choose the category for utilities and productivity, not games, social or communication. The honest
answer to the rest is no: no violence, sex, drugs, gambling or bad language, nothing to buy, users cannot meet or send
each other anything, no location, no personal data shared. Expect a rating for all ages.

**Packages:** the `.msix`. Leave *Windows 10/11 Desktop* as the only device family.

**Store listings:** English (United States) is required, because the package declares it. Add Bangla (Bangladesh) with
*Manage languages*. To fill in both from a file, export the listings first and put the text into that file: Partner
Center only takes back its own columns and IDs.

**Submission options → restricted capabilities → `runFullTrust`**

```
Bangla Keyboard is a classic Win32 desktop program (Rust, Windows API) packaged as MSIX. It turns what the user types in English letters into Bangla in whatever desktop program has the focus. This needs full trust, because an app container cannot:
- see key presses meant for other programs (SetWindowsHookEx with WH_KEYBOARD_LL),
- type the chosen word into them (SendInput),
- find the text cursor and recognise password fields through UI Automation and Active Accessibility, to show the suggestions beside the text and to stay out of passwords,
- have an icon with a menu in the notification area (Shell_NotifyIcon).
It never asks for administrator rights, installs no driver or service, and contains no network code. Key presses are not logged or sent. The program is open source: https://github.com/ohidurbappy/bangla-keyboard
```

**Submission options → notes for certification**

```
Thank you for testing Bangla Keyboard. No account, no internet connection and no Bangla keyboard layout is needed.

The app has no main window. It runs in the notification area: look for the icon with the letter অ near the clock, if necessary behind the "Show hidden icons" arrow. The first start opens a help window; close it to go on. Starting the app again from the Start menu opens its tools.

To test typing:
1. Open Notepad and type: ami tomake bhalobashi
   While you type, a list of Bangla words appears near the text. Each Space writes the highlighted word. The result is: আমি তোমাকে ভালোবাসি
2. Type: school   and press 2 instead of Space, to take the second word of the list: স্কুলে
3. Press Ctrl+Space, or click the icon, to switch to English. Typing is normal again. Do the same to return to Bangla.
4. Open the Start menu and type: valo   The suggestions appear above the Start menu, or beside it if there is no room above, because Windows does not let programs draw over the Start menu.

To test the tools: right-click the icon and choose Tools. In "Numbers", type 1234567.50.

"Start with Windows" in the same menu is off until the user turns it on. "Quit" ends the app.

By design it stays out of password fields and of programs that run as administrator.
Settings and learned words are saved only in the app's own data folder, and uninstalling removes them.
```

## Making the pictures again

The screenshots show the program's own windows and popup, drawn by a test, on a plain background. Needs Node and Edge.

```powershell
$env:BANGLA_KEYBOARD_PICTURES = "$PWD\target\store"
cargo test -p bangla-windows store_pictures -- --ignored
node packaging/store/draw-listing.mjs target/store
```

After changing an icon, run `node packaging/windows/draw-assets.mjs` too. It makes the icons of the package and
`app-tile-300.png`.
