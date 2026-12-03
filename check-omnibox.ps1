# Prints the same verdict hook.rs computes: is the focused element the
# Chromium address bar? Click around (Chrome address bar, Google search box,
# a web comment box, Notepad) and watch. Ctrl+C to stop.
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

$last = ""
while ($true) {
    try {
        $el = [System.Windows.Automation.AutomationElement]::FocusedElement
        if ($null -ne $el) {
            $class = $el.Current.ClassName
            $isOmnibox = ($class -eq "OmniboxViewViews")
            $proc = (Get-Process -Id $el.Current.ProcessId -ErrorAction SilentlyContinue).ProcessName
            $line = "$proc | class='$class' | $(
                if ($isOmnibox) { "== OMNIBOX (Vime se dung Shift+Left)" }
                elseif ($proc -match 'chrome|msedge|brave|vivaldi|opera|coccoc') { "trong browser, khong phai omnibox (Backspace thuong)" }
                else { "ngoai browser (Backspace thuong)" }
            )"
            if ($line -ne $last) {
                Write-Host $line
                $last = $line
            }
        }
    } catch {
        $msg = "err: $($_.Exception.Message)"
        if ($msg -ne $last) { Write-Host $msg; $last = $msg }
    }
    Start-Sleep -Milliseconds 300
}
