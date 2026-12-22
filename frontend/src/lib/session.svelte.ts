export type Me = {
  actor: string;
  person_id: string | null;
  has_password: boolean;
  password_login: boolean;
  public_url: string | null;
};

export const session = $state<{ me: Me | null }>({ me: null });
