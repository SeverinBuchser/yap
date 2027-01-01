# Changelog

## [0.7.0](https://github.com/SeverinBuchser/yap/compare/v0.6.0...v0.7.0) (2027-01-01)


### Features

* a Backend hears when its Terminal's command ends ([01734b3](https://github.com/SeverinBuchser/yap/commit/01734b3773159ecaae2c546b10cf6229173797fe)), refs [#51](https://github.com/SeverinBuchser/yap/issues/51)
* a Reference carries the Plugin's own data ([f62e399](https://github.com/SeverinBuchser/yap/commit/f62e39991d0dbe921d940a76efd634297ffcb825)), refs [#53](https://github.com/SeverinBuchser/yap/issues/53)
* Commands in ⌘P, and reloading the Workspace's environment ([#44](https://github.com/SeverinBuchser/yap/issues/44)) ([34aa181](https://github.com/SeverinBuchser/yap/commit/34aa18161d67fadb0fbd7a5ac905fe47910912fc))
* Plugin settings, beside yap's own ([180a74e](https://github.com/SeverinBuchser/yap/commit/180a74e11abceece7247c6b630167f9d4cba0ae8)), refs [#50](https://github.com/SeverinBuchser/yap/issues/50)
* the issues Card installs gh or glab and signs in, in a Terminal ([f683ad5](https://github.com/SeverinBuchser/yap/commit/f683ad549dda655d00cc8f0b23d72a4ccfbc2973)), refs [#56](https://github.com/SeverinBuchser/yap/issues/56)
* the issues Card makes References and answers an Agent with a Pick ([fb8f6c2](https://github.com/SeverinBuchser/yap/commit/fb8f6c22609e0d9b58b84e51f6e959b770ab066a)), refs [#55](https://github.com/SeverinBuchser/yap/issues/55)
* the issues Card, browse one repository's Issues ([e7576f3](https://github.com/SeverinBuchser/yap/commit/e7576f340764d9b4a7ca277f5d3dc8601c832ed3)), refs [#54](https://github.com/SeverinBuchser/yap/issues/54)
* the yap skill teaches Agents every yap command ([3c8232b](https://github.com/SeverinBuchser/yap/commit/3c8232bdb008b47738b7b0c2fac4b8a1f467bcd8))
* yap logs a Plugin's page that isn't over its Card ([d02d252](https://github.com/SeverinBuchser/yap/commit/d02d252c1bbaa4bb5d1541b28e28b09040010ec4)), refs [#46](https://github.com/SeverinBuchser/yap/issues/46)
* yap.markdown in the Plugin interface ([a2e2774](https://github.com/SeverinBuchser/yap/commit/a2e2774c28a6f091810ce28447622dee539c88b9)), refs [#52](https://github.com/SeverinBuchser/yap/issues/52)


### Bug Fixes

* a Prompt at bash 5.2's prompt reaches the Agent whole ([0e9bcb2](https://github.com/SeverinBuchser/yap/commit/0e9bcb2ebda64eff630abc48f33f3bf802d5690d))
* a Prompt at fish 4's prompt starts the Agent ([64617bc](https://github.com/SeverinBuchser/yap/commit/64617bc3e764da9fdea3888eb281af83932c3073)), refs [#45](https://github.com/SeverinBuchser/yap/issues/45)
* copy all you mark in Claude Code, open web links, and give Focus on the first click ([0755443](https://github.com/SeverinBuchser/yap/commit/0755443f71ab8d27041f4d7334f64cae0709bc01))
* programs in yap can ask for the microphone and the rest macOS protects ([5d8af20](https://github.com/SeverinBuchser/yap/commit/5d8af200ca5f8d0c7d39c2906f40ebe1ac0974e8)), refs [#47](https://github.com/SeverinBuchser/yap/issues/47)
* the yap status row survives /clear, and /yap hints its argument ([715167c](https://github.com/SeverinBuchser/yap/commit/715167c96fd9d22aec3cefaab731edba5b854150))

## [0.6.0](https://github.com/SeverinBuchser/yap/compare/v0.5.1...v0.6.0) (2026-12-12)


### Features

* a request that opens a Card names its Opener, and whether a command waits on it ([#41](https://github.com/SeverinBuchser/yap/issues/41)) ([d0fcdf9](https://github.com/SeverinBuchser/yap/commit/d0fcdf990ea1653a5a45eed4e2e140fe571ce71e))
* a Terminal's Card shows its number in its header ([cdf6520](https://github.com/SeverinBuchser/yap/commit/cdf6520a18f4538be1a83ec0e8eeae0aeaabc207))
* Claude in yap shows its Terminal and the Replies it waits on in its status line ([7dbaf6d](https://github.com/SeverinBuchser/yap/commit/7dbaf6d556984696fb2d9f89c386cb7f509dfbed))
* new Cards open in a Home, never over their Opener, and a file opened to look is the Loose Viewer ([#41](https://github.com/SeverinBuchser/yap/issues/41)) ([1be7fe0](https://github.com/SeverinBuchser/yap/commit/1be7fe0c344b7010ae99f18ca281787987d49f70))
* the window's title is the Workspace's name, as in VS Code ([078e9e6](https://github.com/SeverinBuchser/yap/commit/078e9e639131881ae10a2383fb6e58331b59f260))

## [0.5.1](https://github.com/SeverinBuchser/yap/compare/v0.5.0...v0.5.1) (2026-12-10)


### Miscellaneous Chores

* release 0.5.1 ([5218018](https://github.com/SeverinBuchser/yap/commit/5218018226ba5afe62b85804807a8c7880a1e8ec))

## [0.5.0](https://github.com/SeverinBuchser/yap/compare/v0.4.0...v0.5.0) (2026-12-10)


### Features

* move Focus between Cards, into the prompt bar and through its select by keyboard ([bd774b5](https://github.com/SeverinBuchser/yap/commit/bd774b5995332d552b721b3f6249668df2e5dec7))


### Bug Fixes

* a Card's reply bar takes no Reply once its command heard the Card end ([4011d37](https://github.com/SeverinBuchser/yap/commit/4011d37b89973a1b7adbf804100333e3cad4c4e0))
* no black bar under a Terminal's last row ([2b62c85](https://github.com/SeverinBuchser/yap/commit/2b62c8511037c96805d57625e21ed47e6cad8829))
* restarting into an update keeps yap's icon pinned in the Dock ([3ec97dd](https://github.com/SeverinBuchser/yap/commit/3ec97dd91a269c4f8c5fac823b638162b84dcabe))
* the History's Changes show no stray "null" ([24b4567](https://github.com/SeverinBuchser/yap/commit/24b45678039ff70793c265c36e1f0fbf8ccbd891))
* the prompt bars drop their bracketed hints ([b2e3955](https://github.com/SeverinBuchser/yap/commit/b2e3955100f4bf54bdbfccb765c3a7925b15a519))

## [0.4.0](https://github.com/SeverinBuchser/yap/compare/v0.3.0...v0.4.0) (2026-12-10)


### ⚠ BREAKING CHANGES

* `yap history` is gone. Use `yap plugin open history --input '{"path":…,"commit":…}'`, with --wait for a Reply as before.

### Features

* Plugins add Actions to other Cards ([110d84c](https://github.com/SeverinBuchser/yap/commit/110d84cf3222f9cf785bcc462d226f0c8780965b))
* the History is a Built-in Plugin ([dee27e2](https://github.com/SeverinBuchser/yap/commit/dee27e2d7b20553d3afb2a0969d17e065e03e904))
* the prompt bar picks where Prompts go, a Terminal or a new one ([25f3229](https://github.com/SeverinBuchser/yap/commit/25f3229d970012667f146af4bad98315ff7e7e23))


### Bug Fixes

* the search lists Plugins among the views, and says what they do ([5ede78a](https://github.com/SeverinBuchser/yap/commit/5ede78aefc73152de5bf4dfb494b7f1c9a5a9b19))
* the split fan's outlines morph from one choice to the next ([#36](https://github.com/SeverinBuchser/yap/issues/36)) ([1eba8fa](https://github.com/SeverinBuchser/yap/commit/1eba8fa33ffa3a9274629ec51075995b175b9a24))

## [0.3.0](https://github.com/SeverinBuchser/yap/compare/v0.2.0...v0.3.0) (2026-12-10)


### Features

* a Backend can open a Terminal running a command line ([b218f1a](https://github.com/SeverinBuchser/yap/commit/b218f1abf08ec2623ac73319542043ef5c914251))
* the Docker Card fits a narrow Card, and rows open with one chevron ([53b955f](https://github.com/SeverinBuchser/yap/commit/53b955fb54ddb57709f117a377f91df6fceb3865))
* the Docker Card opens a shell in a container, and copies names and IDs ([5c1642d](https://github.com/SeverinBuchser/yap/commit/5c1642d66a53906bbc70bed4678e31b68b767deb))
* the Docker Card's shell is the richest the container has, or none ([ac184f8](https://github.com/SeverinBuchser/yap/commit/ac184f85790458fc670d9d579556df717ae72708))


### Bug Fixes

* a Backend finds the docker Docker Desktop installs in ~/.docker/bin ([67124c5](https://github.com/SeverinBuchser/yap/commit/67124c5cc7185c5ef9a7cadb0d7112a0ef813bbe))
* the Docker Card isn't sent its list again for networks in another order ([4ddff4f](https://github.com/SeverinBuchser/yap/commit/4ddff4f99d285cb303a6c5d8bff3dac662b6f736))

## [0.2.0](https://github.com/SeverinBuchser/yap/compare/v0.1.0...v0.2.0) (2026-12-10)


### Features

* ⌘W closes the Card with Focus, and Focus moves to its place ([#33](https://github.com/SeverinBuchser/yap/issues/33)) ([6538785](https://github.com/SeverinBuchser/yap/commit/6538785ae42ad8666b379eae9b4da7970a36e39d))
* a File menu opens files and saves and grows the Workspace ([#26](https://github.com/SeverinBuchser/yap/issues/26)) ([7a1cd2a](https://github.com/SeverinBuchser/yap/commit/7a1cd2ae02f09306db403c63f5e2e65c83b9483e))
* drop Cards on pictures, with outlines of the result ([#29](https://github.com/SeverinBuchser/yap/issues/29)) ([75cc475](https://github.com/SeverinBuchser/yap/commit/75cc475f4522ee4fdd9938dc0d0e0d9513c65fe4))
* Plugins bring Backends, ship built in, and open from the Search ([#30](https://github.com/SeverinBuchser/yap/issues/30), [#31](https://github.com/SeverinBuchser/yap/issues/31), [#32](https://github.com/SeverinBuchser/yap/issues/32)) ([fcf55c9](https://github.com/SeverinBuchser/yap/commit/fcf55c9edefd3095aca8b739f0a53d32ddbda030))

## 0.1.0 (2026-12-10)


### Features

* add Plugins, which draw Cards of their own ([#14](https://github.com/SeverinBuchser/yap/issues/14)) ([d1d69b8](https://github.com/SeverinBuchser/yap/commit/d1d69b847a3d379af8cee5d1ff6f5dfad41a6a9e))
* add the Workspace file and the Settings ([1754096](https://github.com/SeverinBuchser/yap/commit/1754096ef5330d265d2ca5ba2890be32fd39ce5b)), closes [#10](https://github.com/SeverinBuchser/yap/issues/10) [#13](https://github.com/SeverinBuchser/yap/issues/13)
* add Themes, with Aura Dark and Aura Light ([#22](https://github.com/SeverinBuchser/yap/issues/22)) ([8c7ecfc](https://github.com/SeverinBuchser/yap/commit/8c7ecfc726f679739065d534379012a13c1118ab))
* build, test and run yap on Linux ([#18](https://github.com/SeverinBuchser/yap/issues/18)) ([914228f](https://github.com/SeverinBuchser/yap/commit/914228feada71de2e16a032328122529501b10d6))
* change the Settings in a Settings Card ([#23](https://github.com/SeverinBuchser/yap/issues/23)) ([a7d4dfe](https://github.com/SeverinBuchser/yap/commit/a7d4dfef6eda81b9165fe61b2a5341b2989a2870))
* **core:** find a Session's Project and watch its files ([518dc2c](https://github.com/SeverinBuchser/yap/commit/518dc2c06cf3bbd6d067c7e7174c0bf74de66295)), closes [#1](https://github.com/SeverinBuchser/yap/issues/1)
* **core:** name a Session after what runs in its foreground ([2f1fca3](https://github.com/SeverinBuchser/yap/commit/2f1fca30d25b0f39ac285ee97610de8b54224b56))
* **core:** read a Project's History from git ([8e6e03e](https://github.com/SeverinBuchser/yap/commit/8e6e03e67470b785097bcf51c552d355d9ccfafc))
* **core:** start the shell in the folder yap was started from ([3c83fe0](https://github.com/SeverinBuchser/yap/commit/3c83fe0c51c7bf9c4c1ebbdaac24fbadda00b6bf))
* find text in a Card with ⌘F ([1fa35f6](https://github.com/SeverinBuchser/yap/commit/1fa35f6c860dd92b371b9f591f2893a4684b7ad7)), closes [#12](https://github.com/SeverinBuchser/yap/issues/12)
* find text in the Workspace's files with ⇧⌘F ([fc1940b](https://github.com/SeverinBuchser/yap/commit/fc1940bdb73ac148a90f2f232561ad108a08a50d)), closes [#21](https://github.com/SeverinBuchser/yap/issues/21)
* first working version of yap ([fc5e30a](https://github.com/SeverinBuchser/yap/commit/fc5e30a3355cc022aee9bbc8462c28e5a5423d8e))
* install yap with install.sh ([#16](https://github.com/SeverinBuchser/yap/issues/16)) ([94d10cf](https://github.com/SeverinBuchser/yap/commit/94d10cf561147ce6c7ad890859c0db46cb0ff6be))
* open any file on disk in a Card ([#24](https://github.com/SeverinBuchser/yap/issues/24)) ([552e098](https://github.com/SeverinBuchser/yap/commit/552e09818f25f235577c21ef1f37e7a81a8d4c8b))
* open several windows, one per Workspace ([#20](https://github.com/SeverinBuchser/yap/issues/20)) ([873e88d](https://github.com/SeverinBuchser/yap/commit/873e88d31e4981975beda13d6a524e567cf37750))
* release yap with release-please ([#15](https://github.com/SeverinBuchser/yap/issues/15)) ([528cfb5](https://github.com/SeverinBuchser/yap/commit/528cfb50cdc462c659fb8673fab6fe0cbc4f7b35))
* rename Project to Workspace, with several Folders ([52372c5](https://github.com/SeverinBuchser/yap/commit/52372c556578b11a9ad70e39e1f08119f4f246ee)), closes [#9](https://github.com/SeverinBuchser/yap/issues/9)
* restore the Layout and Terminals on relaunch ([4b5e2cd](https://github.com/SeverinBuchser/yap/commit/4b5e2cd5f026b73931ba03b4c9b87c8ad01e1719)), closes [#11](https://github.com/SeverinBuchser/yap/issues/11)
* split into a Search, see the History, and run several Terminals ([8eeebe0](https://github.com/SeverinBuchser/yap/commit/8eeebe01cd9f4b14cd607e9225b3a4b4d83e8198))
* view a Project's files in Cards beside the terminal ([7fd280a](https://github.com/SeverinBuchser/yap/commit/7fd280a5e84e23561d8f54f5c4d3c4367dc6aeaa)), closes [#1](https://github.com/SeverinBuchser/yap/issues/1)
* yap is agent first ([5acf297](https://github.com/SeverinBuchser/yap/commit/5acf297195a5cc74440c9d12803eb3776583b413))
* yap updates itself ([#17](https://github.com/SeverinBuchser/yap/issues/17)) ([3ab226f](https://github.com/SeverinBuchser/yap/commit/3ab226f46e94584ce92ba254b602b43efc3cee18))


### Bug Fixes

* check outside files in the core, and let an empty window take a Workspace in place ([#24](https://github.com/SeverinBuchser/yap/issues/24)) ([aaa426d](https://github.com/SeverinBuchser/yap/commit/aaa426d5f28a7c2ef21d631f1a2ccb0bf95cfbb2))
* **core:** open one Session's PTY at a time ([063cf94](https://github.com/SeverinBuchser/yap/commit/063cf9442adbf5acc9a1d0f1116d759a6ad4ea47))
* make a Plugin's Card before awaiting, so a message sent at once isn't lost ([#14](https://github.com/SeverinBuchser/yap/issues/14)) ([ee04ee4](https://github.com/SeverinBuchser/yap/commit/ee04ee45b682e93352d6d617eba5fb9b5bf21dbf))
* make self-update's checks, installs and restarts atomic ([#17](https://github.com/SeverinBuchser/yap/issues/17)) ([3865abc](https://github.com/SeverinBuchser/yap/commit/3865abc2b8dbbf73e58da667ccb6e779b194bfaf))
* open at most one window per Workspace, and hand over to a running yap ([#20](https://github.com/SeverinBuchser/yap/issues/20)) ([45d51eb](https://github.com/SeverinBuchser/yap/commit/45d51eb2c539d2270cab5cc0470cc3e315a779e8))
* read checkForUpdates from your Settings even with no window open ([#20](https://github.com/SeverinBuchser/yap/issues/20)) ([76ea384](https://github.com/SeverinBuchser/yap/commit/76ea384f1b5566b4e2594033eb1ae1aa03733051))
* write the Claude Code plugin to yap's own data folder on Linux ([#18](https://github.com/SeverinBuchser/yap/issues/18)) ([bb8bfaf](https://github.com/SeverinBuchser/yap/commit/bb8bfaf60ef16271eff0c8176374873c9fb3ea74))
