# Hardware support

## Aspa 0.4.2 · Windows x64

| Hardware | Readings | Speed control |
| --- | --- | --- |
| MSI MPG B550 Gaming Plus (MS-7C56) with NCT6687D | CPU and case fan sensors | Experimental on CPU channel 0 and case channels 2 and 3. Automatic calibration is limited to the two case channels. |
| Other motherboards | Fan RPM when a running LibreHardwareMonitor WMI provider shares them | Unavailable |
| NVIDIA GPUs | Temperature, RPM and other readings exposed by the driver | The GPU driver controls the fans |
| AMD and Intel GPUs | No native monitoring yet | Unavailable |

Aspa checks the exact motherboard model. Two boards can use the same controller chip and wire their fan headers differently. A visible RPM reading alone does not establish which control channel drives that fan.

## Before using physical control

Check the [helper requirements and library verification steps](README.md#optional-hardware-helper). Use only one fan controller at a time. If you just want to explore Aspa, **Start demo.cmd** runs five simulated fans. Demo readings tell you nothing about compatibility with your PC.

The CPU fan floor is the higher of 60% and its starting duty. Aspa requests full speed at 70 °C and releases CPU control at 75 °C. The helper attempts to restore firmware control on exit or loss of communication. A driver or helper failure can prevent recovery.

Supervise physical tests. Choose **System → Apply** to return one fan to the motherboard or **Reset all fans** to release all channels. Check the RPM readings afterward. Closing the window can leave Aspa in the tray.

If a fan reports very low or missing RPM, open **Settings → View alerts** to see which fan needs attention. Check that it is spinning before applying settings again. **Settings → Hardware → Sensor diagnostics** shows the most recent readings and which controller owns each channel.

When you restart Aspa, you can review your last applied settings before restoring them. If a profile needs GPU temperature and that reading is missing, wait for it to return or edit the affected case fans to use CPU temperature.

## Help add a board

[Share a compatibility report](https://github.com/Dist6/aspa/issues/new?template=hardware.md) with your board model and the readings you already see. Missing readings are useful too. Leave fan settings unchanged and skip calibration.

Reports help prioritize new boards. Before enabling control, a board needs verified channel mappings, safe limits and tests covering controller conflicts, sensor loss and return to firmware control.

[Back to the roadmap](README.md#hardware-support)
