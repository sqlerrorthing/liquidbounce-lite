import net.minecraft.world.food.FoodData;

/** Loads the classes given as arguments and uses one, then again after stdin is closed. */
public class RunningGame {
    public static void main(String[] classes) throws Exception {
        for (String name : classes) {
            Class.forName(name, false, RunningGame.class.getClassLoader());
        }
        var food = new FoodData();
        print(food);
        System.out.println("running");
        System.in.read();
        print(food);
    }

    private static void print(FoodData food) {
        food.setFoodLevel(20);
        System.out.println("fed " + food.hasEnoughFood());
        food.setFoodLevel(2);
        System.out.println("hungry " + food.hasEnoughFood());
    }
}
