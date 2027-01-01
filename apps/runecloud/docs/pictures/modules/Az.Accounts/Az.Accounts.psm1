function Get-AzContext { [pscustomobject]@{ Account = [pscustomobject]@{ Id = 'alex@contoso.example' }; Subscription = [pscustomobject]@{ Name = 'sub-payroll-nonprod-001' } } }
function Disable-AzContextAutosave { param($Scope) }
function Set-AzContext { param($Subscription) Get-AzContext }
