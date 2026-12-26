import SkillBankPanel from "../skill/components/SkillBankPanel";
import { useSkillBank } from "../skill/store/useSkillBank";

/** The bank's screen in the Settings, on the bank of the daemon (`skillBank`). */
export default function BankHost() {
  const { bank, loaded, refused, refresh } = useSkillBank();
  return <SkillBankPanel bank={bank} loaded={loaded} refused={refused} home="/home/me" onChanged={refresh} />;
}
