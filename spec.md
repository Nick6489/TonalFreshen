# **Development prompt: Windows Audio Plugin Lifecycle Manager**

## **Objective**

Develop a reusable, Rust-first lifecycle management system for Windows audio plugins, covering installation, upgrades, uninstallation, screen reader integration, and optional update notifications.

The first consumer of this system will be [Tonal Alloy](https://github.com/Nick6489/TonalAlloy/?utm_source=chatgpt.com), an accessible parametric and dynamic equalizer written in Rust and distributed in VST3 and CLAP formats, with an out-of-process native editor.

The system must embrace native Windows infrastructure rather than reinventing it. Windows Installer is responsible for installation and servicing, Task Scheduler is responsible for scheduling, Windows Notification Center is responsible for notifications, and native Windows Common Controls are responsible for the update interface.

This is not intended to be another proprietary audio software product manager. It must not introduce a permanently running application, mandatory background service, account system, licensing infrastructure, or unnecessary graphical framework.

## **1. Architecture**

Implement the reusable functionality separately from product-specific configuration. Tonal Alloy should be the first implementation, not a product whose name, paths, or assumptions are embedded throughout the lifecycle management system.

A product should be able to define:

- Product name and publisher.
- Stable Windows Installer upgrade identity.
- Current version.
- Supported processor architectures.
- Supported plugin formats.
- Plugin binaries and installation destinations.
- Associated editors, helpers, and other resources.
- Optional JAWS script packages.
- Release metadata endpoint and update channel.

Prefer a declarative product configuration that can be consumed by the packaging and release tooling.

Use Rust for custom functionality wherever practical and Microsoft Windows APIs directly where appropriate. Use WiX or another suitable MSI authoring tool to generate genuine Windows Installer packages.

Do not introduce a dependency on .NET, wxWidgets, WinUI, Electron, a browser engine, or another substantial UI runtime for the lifecycle manager.

## **2. Windows Installer integration**

All products must be distributed as genuine `.msi` packages.

Windows Installer must remain the authoritative mechanism for installation, repair, upgrade, and removal. Neither the lifecycle manager nor any product may independently replace files owned by Windows Installer.

The installation system must support:

- Standard Windows Apps and Features registration.
- Interactive and unattended installation.
- Explicit feature selection.
- Per-machine deployment where appropriate.
- Correct privilege elevation.
- Transactional installation and rollback.
- Repair and uninstallation.
- Upgrades from previous versions.
- Prevention of accidental downgrades.
- Preservation of user configuration and presets.
- Verbose installation logging through standard Windows Installer mechanisms.

Use stable upgrade identities and appropriate product and package identities. Follow Windows Installer's versioning requirements.

Distribute complete MSI packages for updates rather than introducing MSP patch generation unless there is a demonstrated reason to do otherwise.

### **Audio plugin installation**

Support the conventional system installation locations for each plugin format while allowing custom destinations where appropriate.

For Tonal Alloy, install its VST3 bundle, CLAP plugin, and associated editor as one coherently versioned product.

Investigate Tonal Alloy's existing editor discovery mechanism before deciding how files should be laid out. A shared editor executable must be discoverable from either plugin format without requiring unnecessary duplication.

Ensure that plugin and editor versions remain compatible. An upgrade must not leave the user with an incompatible combination of plugin binaries and helper executables.

## **3. JAWS script integration**

Some products may require JAWS scripts to compensate for screen reader-specific behavior or defects.

Tonal Alloy currently needs JAWS integration because the ExactSlider control does not consistently provide truthful spoken feedback through JAWS without it.

Treat this integration as a compatibility requirement, not an optional enhancement to the product's accessibility.

### **Installation behavior**

- Detect installed JAWS versions dynamically.
- Do not hardcode particular version numbers or release years.
- Determine supported languages and appropriate script directories.
- Display JAWS integration options only when JAWS is detected and the product supplies JAWS scripts.
- Select compatible JAWS script installations by default.
- Allow the user to deselect individual installations or opt out entirely.
- Explain that declining the scripts may result in inaccurate screen reader feedback.

**JAWS script installation is opt-out when applicable.**

For unattended installations, provide documented MSI properties controlling JAWS integration without requiring interactive dialogs. Appropriately scoped, compatible installations should be selected by default.

### **Script management**

Support:

- Current-user and shared script installations where appropriate.
- Compilation with the appropriate JAWS compiler.
- Installation of precompiled scripts where appropriate.
- Detection of existing scripts and potential conflicts.
- Preservation of unrelated scripts and user modifications.
- Upgrade, repair, and removal of product-owned scripts.
- Recovery from partial installation failures.
- Installation into additional JAWS versions after the product has already been installed.

Pay particular attention to the distinction between the interactive user's identity and the identity under which an elevated MSI executes. Never accidentally install user-specific scripts into the administrator's or SYSTEM's profile.

Investigate [JFW_NSH](https://github.com/campg2j003/jfw_nsh?utm_source=chatgpt.com) as a reference for existing JAWS installation knowledge, including its handling of multiple versions, languages, installation paths, and script compilation.

Independently implement the required functionality unless an explicit licensing review determines that incorporating existing code is appropriate.

The JAWS integration component should be usable independently of MSI packaging so that its functionality can be reused and tested.

## **4. Optional update discovery**

Update discovery must be completely separate from update installation.

**Automatic update checking is opt-in. Automatic update installation is not supported.**

During interactive installation, offer an unchecked option:

> Notify me when new versions are available.

When enabled, register a lightweight task using Windows Task Scheduler.

The task must:

- Run under the appropriate user's account.
- Require no administrative privileges to check for updates.
- Run periodically and optionally at user logon.
- Avoid overlapping executions.
- Check installed product versions using Windows Installer inventory.
- Retrieve release metadata over HTTPS.
- Identify applicable newer releases.
- Submit native Windows notifications when appropriate.
- Exit promptly when its work is complete.

There must be no permanently running update process and no service.

Prefer a single scheduled task per opted-in user that can eventually check all participating products. Installing additional products must not unnecessarily multiply background processes or scheduled tasks.

If the user has not opted into update checks, the scheduled updater must not perform network activity on behalf of that product.

Provide a manually invoked update check that remains available even when periodic checks are disabled.

## **5. Native Windows notifications**

When a new version is available, the scheduled task must submit a genuine Windows app notification that is retained in Windows Notification Center, subject to the user's operating system notification preferences.

It must not:

- Open a dialog automatically.
- Steal keyboard focus.
- Display a custom notification window.
- Interrupt audio production.
- Launch the plugin editor.
- Launch the installer.
- Produce repeated notifications for the same release without a reason.

Example notification:

> **Tonal Alloy update available**
>
> Version 1.2.0 is available. Select this notification to view changes and installation options.

Use the supported Windows desktop notification and activation mechanisms.

Implement the notification identity and activation registration necessary for an unpackaged desktop application installed through MSI. Notification activation must work after the original updater process has exited.

Do not use a system tray balloon as a substitute for a genuine Windows app notification.

Respect Windows notification settings, including Do Not Disturb. Do not attempt to bypass them.

## **6. Update interaction and appearance**

When the user activates an update notification, launch the lifecycle manager in interactive mode.

Use the native Windows `TaskDialogIndirect` API through Microsoft's Rust Windows bindings, or a suitably lightweight wrapper if justified.

Embed the appropriate application manifest to enable version 6 of the Windows Common Controls library and current Windows visual styles.

The interface should look and behave like a native Windows system dialog. Do not custom-draw controls or attempt to reproduce Windows styling manually.

The dialog must present:

- Product name.
- Installed version.
- Available version.
- Release date, when provided.
- Changelog or release notes.
- Update size, when known.

Provide the following actions:

- Download and install.
- Remind me later.
- Skip this version.
- Cancel.

Expandable details may be used for longer changelogs, provided they remain accessible.

The dialog must be fully operable with the keyboard and usable with NVDA, JAWS, and Narrator without product-specific screen reader scripts.

Use native progress indicators for downloading packages. Report failures using native dialogs with meaningful, actionable error messages.

Do not introduce a larger GUI framework unless Task Dialogs are demonstrated to be insufficient for an actual requirement.

## **7. Update installation and audio host safety**

Audio plugins do not own their host processes. Treat this as a fundamental architectural constraint.

A product may remain loaded into a DAW's address space even when its editor is closed or when the plugin has been removed from a project.

An update must never:

- Automatically close a DAW.
- Terminate an audio host process.
- Attempt to save or manipulate the host's projects.
- Replace a loaded plugin binary.
- Schedule silent replacement of a plugin binary at reboot.
- Force the user to restart Windows.
- Interrupt an ongoing recording, broadcast, rendering job, or mixing session.

Use Windows Restart Manager and appropriate file-in-use checks to identify processes holding relevant files open.

Do not rely exclusively on a hardcoded list of known DAW executable names.

Disable automatic application shutdown during MSI servicing. If files required for an upgrade remain in use, identify affected applications where possible and ask the user to close them manually.

Allow the user to retry or postpone the installation.

Apply these safeguards to direct MSI upgrades as well as upgrades launched through the lifecycle manager. Unattended upgrades encountering locked plugin files must fail safely with a documented error rather than shutting down the host or silently queuing replacement files.

If the user selects Download and install:

1. Download the appropriate MSI.
2. Verify its authenticity and integrity.
3. Determine whether installation can safely proceed.
4. If necessary, request that the user close affected applications.
5. Invoke Windows Installer.
6. Allow Windows Installer to perform the upgrade.
7. Report the actual installation result.

The lifecycle manager must not implement its own binary replacement mechanism.

## **8. Release discovery and security**

Initially support GitHub Releases as a distribution source. Design release discovery so that an independently hosted release manifest can also be supported without restructuring the application.

Release metadata should identify:

- Product.
- Version.
- Architecture.
- Release channel.
- Release date.
- Changelog.
- MSI download location.
- Package size.
- Cryptographic digest.

Establish a verifiable publisher trust mechanism for update packages. Prefer Authenticode-signed MSI packages with publisher verification. If signing infrastructure is not yet available, explicitly document the limitation and implement an appropriate authenticated release mechanism before enabling production update installation.

A checksum obtained from the same untrusted source as a package is not, by itself, proof of publisher authenticity.

Treat remote metadata and release notes as untrusted data. Never execute instructions, command lines, or scripts supplied by release metadata.

Support stable releases by default. Prerelease channels should require explicit selection.

Handle unavailable networks, invalid metadata, corrupt downloads, interrupted downloads, invalid signatures, and incompatible packages gracefully.

A failed background check should not interrupt the user with an error dialog.

Do not collect telemetry.

## **9. Lifecycle management outside updates**

Provide an accessible way to manage installed products without creating a permanently running product manager.

At minimum, users should be able to:

- Manually check for updates.
- Enable or disable periodic update notifications.
- Manage applicable JAWS script integrations.
- View the installed product version.

Use Windows Installer's native repair and uninstallation functionality rather than duplicating it.

Consider providing a Start menu entry for these lifecycle operations, distinct from the plugin editor itself.

When a product is uninstalled:

- Remove its update registration.
- Remove outstanding scheduled work specific to that product.
- Remove its notification registrations where appropriate.
- Remove files owned by the product.
- Preserve unrelated scripts, user presets, and user-created content.
- Retain shared lifecycle infrastructure if another installed product requires it.

When the final participating product is removed, clean up the shared lifecycle infrastructure and scheduled tasks.

## **10. Accessibility standards**

The lifecycle manager is itself required to be accessible.

Do not assume that an interface is accessible merely because it uses native controls.

Verify:

- Predictable keyboard navigation.
- Correct focus placement.
- Accessible names and roles.
- Accurate progress reporting.
- Readable changelogs.
- Accessible notification activation.
- Clear error reporting.
- Appropriate behavior during privilege elevation.
- Operation with high-contrast themes and DPI scaling.

Test with NVDA, JAWS, and Narrator.

Do not use direct speech APIs as a substitute for correct operating system accessibility semantics.

## **11. Tonal Alloy integration**

Inspect the current Tonal Alloy repository, including its `AGENTS.md`, architecture, plugin discovery mechanisms, editor communication protocol, existing installation tooling, and release workflow.

Integrate the lifecycle manager without introducing update-related network activity into the plugin or its audio processing process.

Neither the VST3 nor CLAP module should have any responsibility for checking for updates, downloading files, registering scheduled tasks, or launching installation operations.

Preserve existing plugin identifiers, parameter identifiers, project compatibility, and preset compatibility.

Do not use [Freshen](https://github.com/nick6489/freshen) to replace MSI-managed binaries.

Maintain separation between lifecycle management and audio processing so that future products can use the same installation and update infrastructure without inheriting Tonal Alloy's implementation.

## **12. Testing and acceptance criteria**

Test at least the following scenarios on actual Windows installations:

- Fresh installation without JAWS.
- Fresh installation with one JAWS version.
- Fresh installation with multiple JAWS versions.
- JAWS integration explicitly declined.
- JAWS installed after the plugin.
- Existing third-party or user-modified scripts.
- Update notifications enabled and disabled.
- Update discovery while no DAW is running.
- Update discovery while a DAW is running.
- Notification activation after the scheduled task has exited.
- Update installation while a plugin is loaded.
- Successful installation after closing the host.
- Failed, interrupted, and cancelled installations.
- Upgrade from a previous product version.
- Repair and uninstallation.
- Silent enterprise installation and upgrade.
- Shared lifecycle management across multiple installed products.
- Removal of the final participating product.
- Invalid or unauthenticated update packages.
- Complete keyboard and screen reader operation.

Do not claim a scenario has been tested unless it has actually been exercised. Distinguish automated tests from manual accessibility and DAW integration testing.

## **13. Implementation priorities**

Before implementing the full system, establish three small proofs of concept:

1. A genuine MSI capable of installing and upgrading Tonal Alloy safely.
2. A Rust executable capable of detecting JAWS installations and determining their correct script destinations.
3. A Rust executable capable of submitting a native Windows notification, receiving its activation after the process has exited, and presenting an accessible, visually themed Task Dialog.

Once these are proven, integrate them into the reusable lifecycle management system.

Keep the implementation proportionate to actual requirements. Do not build a dependency resolver, alternative package manager, software storefront, licensing platform, or general-purpose distribution ecosystem.

The objective is to make installation and maintenance uneventful, reliable, accessible, and thoroughly integrated with Windows.
